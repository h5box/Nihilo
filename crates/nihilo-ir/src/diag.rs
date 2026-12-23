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

    /// Terminal rendering with the offending source line when it is available.
    pub fn render(&self, source: Option<&str>) -> String {
        let mut out = String::new();
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        };
        let _ = writeln!(out, "{sev}[{}]: {}", self.code, self.message);
        if let Some(s) = &self.span {
            let _ = writeln!(out, "  --> {}:{}:{}", s.file, s.line, s.col);
            if let Some(line) = source.and_then(|t| t.lines().nth(s.line as usize - 1)) {
                let num = s.line.to_string();
                let pad = " ".repeat(num.len());
                let start = s.col as usize - 1;
                let width = if s.end_line == s.line {
                    (s.end_col as usize).saturating_sub(s.col as usize).max(1)
                } else {
                    line.chars().count().saturating_sub(start).max(1)
                };
                // Keep tabs as tabs so the caret lines up.
                let lead: String =
                    line.chars().take(start).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
                let _ = writeln!(out, " {pad} |\n {num} | {line}\n {pad} | {lead}{}", "^".repeat(width));
            }
        }
        if let Some(h) = &self.help {
            let _ = writeln!(out, "  help: {h}");
        }
        out
    }
}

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
        if !self.0.contains(&d) {
            self.0.push(d);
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
        let one = |d: &Diag| d.render(d.span.as_ref().and_then(|s| sources.get(&s.file)).map(String::as_str));
        self.0.iter().map(one).collect::<Vec<_>>().join("\n")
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
}
