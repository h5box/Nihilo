//! Rows and columns out of a text, whatever stands between them.

use super::columns::{Column, decimal, named};

pub struct Grid {
    columns: Vec<Option<Column>>,
    units: Vec<Option<f64>>,
    pub rows: Vec<Vec<String>>,
}

impl Grid {
    pub fn find(&self, c: Column) -> Option<usize> {
        self.columns.iter().position(|x| *x == Some(c))
    }
    pub fn unit_of(&self, c: Column) -> Option<f64> {
        self.units[self.find(c)?]
    }
}

/// Lines above the headings that programs fill with what they are proud of.
const LONGEST_PREAMBLE: usize = 60;

pub fn read(text: &str) -> Option<Grid> {
    let (delimiter, text) = match text.strip_prefix("sep=").and_then(|t| Some((t.chars().next()?, t.split_once('\n')?.1))) {
        Some((d, rest)) => (Some(d), rest),
        None => (None, text),
    };
    let tried = delimiter.map_or(vec![',', ';', '\t', '|'], |d| vec![d]);
    let mut best: Option<(usize, Grid)> = None;
    for delimiter in tried {
        // Most files are decided by their head.
        if !text.contains(delimiter) {
            continue;
        }
        let records = records(text, delimiter);
        for (at, record) in records.iter().take(LONGEST_PREAMBLE).enumerate() {
            let Some((columns, units, known)) = headings(record) else { continue };
            if best.as_ref().is_none_or(|(n, _)| known > *n) {
                let rows = records[at + 1..].iter().filter(|r| !r.first().is_some_and(|c| c.starts_with('#'))).cloned().collect();
                best = Some((known, Grid { columns, units, rows }));
            }
            break;
        }
    }
    let mut grid = best.map(|(_, g)| g).or_else(|| aligned(text)).or_else(|| bare(text))?;
    if let Some(unit) = unit_said(text) {
        grid.units.iter_mut().for_each(|u| *u = u.or(Some(unit)));
    }
    Some(grid)
}

/// Fields between `delimiter`, with quotes as in CSV.
pub fn records(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let (mut record, mut field) = (Vec::new(), String::new());
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if field.trim().is_empty() => {
                field.clear();
                quoted = true;
            }
            '\r' => {}
            '\n' if !quoted => {
                record.push(std::mem::take(&mut field));
                out.push(std::mem::take(&mut record));
            }
            // What stands in a cell may end up in a comment of the source, which ends with the line.
            '\n' => field.push(' '),
            c if c == delimiter && !quoted => record.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    record.push(field);
    out.push(record);
    out.retain(|r: &Vec<String>| r.iter().any(|f| !f.trim().is_empty()));
    out
}

type Headings = (Vec<Option<Column>>, Vec<Option<f64>>, usize);

/// What the cells of a row mean if they are headings, and how many are known.
fn headings(cells: &[String]) -> Option<Headings> {
    let found: Vec<_> = cells.iter().map(|c| named(c)).collect();
    // `Mid X` is the middle of the part, `Ref X` some point of it: one is enough.
    let best = |c: Column| found.iter().flatten().filter(|(k, ..)| *k == c).map(|(_, rank, _)| *rank).min();
    let mut columns: Vec<Option<Column>> = Vec::new();
    for f in &found {
        let column = f.as_ref().filter(|(c, rank, _)| best(*c) == Some(*rank)).map(|(c, ..)| *c);
        columns.push(column.filter(|c| !columns.contains(&Some(*c))));
    }
    let known = columns.iter().flatten().count();
    let of_little_use = [Column::Designator, Column::Comment, Column::Description, Column::Maker, Column::Pads];
    let says_something = columns.iter().flatten().any(|c| !of_little_use.contains(c));
    let units = found.iter().map(|f| f.as_ref().and_then(|(.., unit)| *unit)).collect();
    (columns.contains(&Some(Column::Designator))
        && known >= 2
        && (says_something || known >= 3 || columns.contains(&Some(Column::Comment))))
    .then_some((columns, units, known))
}

/// Columns made of blanks: every heading starts or ends where its cells do.
fn aligned(text: &str) -> Option<Grid> {
    let lines: Vec<&str> = text.lines().collect();
    let (at, spans) = lines.iter().take(LONGEST_PREAMBLE).enumerate().find_map(|(i, l)| Some((i, heading_spans(l)?)))?;
    let line = lines[at];
    let cells: Vec<String> = spans.iter().map(|(a, b)| line[*a..*b].trim_start_matches('#').to_string()).collect();
    let (columns, units, _) = headings(&cells)?;
    let mut rows = Vec::new();
    for l in lines[at + 1..].iter().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let words = word_spans(l);
        // A value may be empty or hold blanks; then the places decide.
        rows.push(if words.len() == spans.len() {
            words.iter().map(|(a, b)| l[*a..*b].trim_matches('"').to_string()).collect()
        } else {
            by_place(l, &words, &spans)
        });
    }
    Some(Grid { columns, units, rows })
}

/// Gives every word to the heading above it.
fn by_place(line: &str, words: &[(usize, usize)], headings: &[(usize, usize)]) -> Vec<String> {
    let mut cells = vec![String::new(); headings.len()];
    for (a, b) in words {
        let gap = |h: &(usize, usize)| h.0.saturating_sub(*b) + a.saturating_sub(h.1);
        let Some(i) = (0..headings.len()).min_by_key(|i| gap(&headings[*i])) else { continue };
        if !cells[i].is_empty() {
            cells[i].push(' ');
        }
        cells[i].push_str(line[*a..*b].trim_matches('"'));
    }
    cells
}

/// Places of the words of a line; quotes hold words together.
fn word_spans(line: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut start, mut quoted) = (None, false);
    for (i, c) in line.char_indices() {
        if c == '"' {
            quoted = !quoted;
        }
        match start {
            Some(s) if c.is_whitespace() && !quoted => {
                out.push((s, i));
                start = None;
            }
            None if !c.is_whitespace() => start = Some(i),
            _ => {}
        }
    }
    out.extend(start.map(|s| (s, line.len())));
    out
}

/// The headings of a line without delimiters. `Mid X` is one.
fn heading_spans(line: &str) -> Option<Vec<(usize, usize)>> {
    let mut words = word_spans(line);
    if words.first().is_some_and(|(a, b)| &line[*a..*b] == "#") {
        words.remove(0);
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (a, b) in words {
        match out.last_mut() {
            Some(last) if matches!(&line[a..b], "X" | "Y") && a - last.1 == 1 => last.1 = b,
            _ => out.push((a, b)),
        }
    }
    let known: Vec<Column> = out.iter().filter_map(|(a, b)| named(&line[*a..*b])).map(|(c, ..)| c).collect();
    let has = |c| known.contains(&c);
    (has(Column::Designator) && (has(Column::X) && has(Column::Y) || known.len() >= 4) && known.len() * 2 > out.len()).then_some(out)
}

/// Eagle writes name, x, y, angle, value and package without headings.
fn bare(text: &str) -> Option<Grid> {
    let mut rows = Vec::new();
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        let words: Vec<&str> = l.split_whitespace().collect();
        let (name, rest) = words.split_first()?;
        let numbers = rest.iter().take(3).filter(|w| decimal(w).is_some()).count();
        if !(4..=8).contains(&words.len())
            || numbers < 3
            || !name.starts_with(|c: char| c.is_alphabetic())
            || !name.ends_with(|c: char| c.is_ascii_digit())
        {
            return None;
        }
        let package = if words.len() > 4 { words[words.len() - 1] } else { "" };
        let value = words.get(4..words.len() - 1).map(|w| w.join(" ")).unwrap_or_default();
        rows.push([*name, words[1], words[2], words[3], &value, package].map(str::to_string).to_vec());
    }
    let columns = [Column::Designator, Column::X, Column::Y, Column::Rotation, Column::Value, Column::Footprint];
    (!rows.is_empty()).then(|| Grid { columns: columns.map(Some).to_vec(), units: vec![None; 6], rows })
}

/// `## Unit = inches`, `Units used: mil`, `X,Y in mils`
fn unit_said(text: &str) -> Option<f64> {
    text.lines().take(LONGEST_PREAMBLE).find_map(|l| {
        let l = l.to_ascii_lowercase();
        if !l.contains("unit") && !l.contains("x,y in ") {
            return None;
        }
        l.split(|c: char| !c.is_ascii_alphabetic()).find_map(|w| match w {
            "mm" | "millimeters" | "millimetres" | "metric" => Some(1.0),
            "inch" | "inches" | "imperial" => Some(25.4),
            "mil" | "mils" => Some(0.0254),
            _ => None,
        })
    })
}
