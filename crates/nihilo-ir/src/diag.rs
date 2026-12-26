//! Machine-readable diagnostics. Every complaint any stage makes is a [`Diag`]
//! with a stable code, so an agent can react to the code rather than the prose.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// A place in a source file. Lines and columns are 1-based; columns count
/// characters, not bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Note,
    Warning,
    Error,
}

/// One finding. Code prefixes:
///
/// | prefix | stage |
/// |---|---|
/// | `L` | language: lexing, parsing |
/// | `E` | elaboration: names, types, packages, pin assignment |
/// | `I` | inference: something Nihilo added or chose for you |
/// | `C` | `check`: static physical laws |
/// | `S` | firmware build and `sim` |
/// | `F` | `fab`: placement, routing, design and manufacturing rules, cost |
/// | `M` | enclosure and jig |
/// | `P` | heat, copper, edges, emissions |
/// | `R` | `redteam` |
/// | `D` | `decompile` |
/// | `B` | bodies and joints: robot descriptions, motion |
/// | `T` | tools: missing compiler, I/O |
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diag {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    /// Paths of the parts, pins (`mcu.PD4`) and nets this is about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subject: Vec<String>,
    /// What to do about it, phrased as an instruction.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    /// Numbers behind the message, for programs.
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub data: serde_json::Value,
}

impl Diag {
    pub fn new(code: &str, severity: Severity, message: impl Into<String>) -> Self {
        Diag {
            code: code.into(),
            severity,
            message: message.into(),
            span: None,
            subject: Vec::new(),
            help: None,
            data: serde_json::Value::Null,
        }
    }
    pub fn error(code: &str, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Error, message)
    }
    pub fn warning(code: &str, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Warning, message)
    }
    pub fn note(code: &str, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Note, message)
    }
    pub fn at(mut self, span: &Span) -> Self {
        self.span = Some(span.clone());
        self
    }
    pub fn at_opt(mut self, span: Option<&Span>) -> Self {
        self.span = span.cloned();
        self
    }
    pub fn about(mut self, subject: impl Into<String>) -> Self {
        self.subject.push(subject.into());
        self
    }
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }
    pub fn data(mut self, data: serde_json::Value) -> Self {
        self.data = data;
        self
    }
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// `error[C032]: the device becomes ..`, for a line of its own.
    pub fn headline(&self) -> String {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        };
        format!("{sev}[{}]: {}", self.code, self.message)
    }

    /// Terminal rendering with the offending source line when it is available.
    pub fn render(&self, source: Option<&str>) -> String {
        self.render_with(source.zip(self.span.as_ref()).and_then(|(text, s)| lines(text).nth(s.line as usize - 1)))
    }

    /// The same with the line it is about.
    fn render_with(&self, line: Option<&str>) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "{}", self.headline());
        if let Some(s) = &self.span {
            let _ = writeln!(out, "  --> {}:{}:{}", s.file, s.line, s.col);
            if let Some(line) = line {
                let num = s.line.to_string();
                let pad = " ".repeat(num.len());
                let (line, start) = part(line, s.col as usize - 1);
                let rest = line.chars().count().saturating_sub(start).max(1);
                let width = if s.end_line == s.line { (s.end_col as usize).saturating_sub(s.col as usize).clamp(1, rest) } else { rest };
                // Keep tabs as tabs so the caret lines up.
                let lead: String = line.chars().take(start).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
                let _ = writeln!(out, " {pad} |\n {num} | {line}\n {pad} | {lead}{}", "^".repeat(width));
            }
        }
        if let Some(h) = &self.help {
            let _ = writeln!(out, "  help: {h}");
        }
        out
    }
}

/// The lines of a source, which end with LF, CR LF or, as on old Macs, with CR alone.
pub fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().flat_map(|l| l.split('\r'))
}

/// What fits on a screen of a long line, and where the column `at` stands in it.
fn part(line: &str, at: usize) -> (String, usize) {
    const WIDEST: usize = 200;
    if line.chars().nth(WIDEST).is_none() {
        return (line.into(), at);
    }
    let from = at.saturating_sub(WIDEST / 2);
    let mut chars = line.chars().skip(from);
    let shown: String = chars.by_ref().take(WIDEST).collect();
    let [before, after] = [from > 0, chars.next().is_some()].map(|cut| if cut { "..." } else { "" });
    (format!("{before}{shown}{after}"), at - from + before.len())
}

/// Nobody reads more errors, and comparing each with all others takes for ever.
const MOST_ERRORS: usize = 1000;

/// Collects diagnostics while a stage keeps going, so one run reports
/// everything it can find.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Diags(pub Vec<Diag>);

impl From<Diag> for Diags {
    fn from(d: Diag) -> Diags {
        Diags(vec![d])
    }
}

impl Diags {
    pub fn push(&mut self, d: Diag) {
        // The same mistake reached through two paths is still one mistake.
        if self.0.contains(&d) {
            return;
        }
        let errors = if d.is_error() { self.count(Severity::Error) } else { 0 };
        if errors < MOST_ERRORS {
            self.0.push(d);
        } else if errors == MOST_ERRORS {
            let text = format!("there are more than {MOST_ERRORS} errors; the others are left out");
            self.0.push(Diag::error("T012", text).help("repair these first: often one mistake makes many"));
        }
    }
    pub fn extend(&mut self, other: Diags) {
        for d in other.0 {
            self.push(d);
        }
    }
    /// All of them as terminal text, quoting `sources` (file name to content)
    /// where available.
    pub fn render(&self, sources: &std::collections::BTreeMap<String, String>) -> String {
        let mut seen: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
        let mut one = |d: &Diag| {
            let line = d.span.as_ref().and_then(|s| {
                let (file, text) = sources.get_key_value(&s.file)?;
                seen.entry(file).or_insert_with(|| lines(text).collect()).get(s.line as usize - 1).copied()
            });
            d.render_with(line)
        };
        self.0.iter().map(&mut one).collect::<Vec<_>>().join("\n")
    }
    pub fn has_errors(&self) -> bool {
        self.0.iter().any(Diag::is_error)
    }
    pub fn count(&self, s: Severity) -> usize {
        self.0.iter().filter(|d| d.severity == s).count()
    }
    pub fn with_code<'a>(&'a self, code: &'a str) -> impl Iterator<Item = &'a Diag> + 'a {
        self.0.iter().filter(move |d| d.code == code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_points_at_the_source() {
        let span = Span { file: "a.nhl".into(), line: 2, col: 5, end_line: 2, end_col: 9 };
        let text = Diag::error("E001", "no such net").at(&span).help("declare it").render(Some("x\n    V5V0 -- a"));
        assert!(text.contains("a.nhl:2:5"), "{text}");
        assert!(text.contains(" 2 |     V5V0 -- a\n   |     ^^^^\n"), "{text}");
        assert!(text.contains("help: declare it"));
    }

    #[test]
    fn a_long_line_is_shown_in_part() {
        let span = Span { file: "a.nhl".into(), line: 1, col: 5001, end_line: 1, end_col: 5003 };
        let line = "x".repeat(5000) + "ab" + &"y".repeat(1_000_000);
        let text = Diag::error("E001", "no such net").at(&span).render(Some(&line));
        assert!(text.len() < 700, "{}", text.len());
        let shown: Vec<&str> = text.lines().collect();
        assert_eq!(shown[3].split('|').nth(1).unwrap().find("ab"), shown[4].split('|').nth(1).unwrap().find("^^"));
    }

    /// Each is compared with all others.
    #[test]
    fn not_more_errors_than_anybody_reads() {
        let mut d = Diags::default();
        (0..5000).for_each(|i| d.push(Diag::error("E001", i.to_string())));
        d.push(Diag::warning("E002", "said all the same"));
        let mut all = Diags::default();
        all.push(Diag::error("E003", "another"));
        all.extend(d);
        assert_eq!((all.0.len(), all.with_code("T012").count(), all.with_code("E002").count()), (1002, 1, 1));
    }
}
