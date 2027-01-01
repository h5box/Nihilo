//! Lexer and parser. The grammar is deliberately tiny; meaning lives in
//! elaboration.
//!
//! ```text
//! file     := { stmt }
//! block    := '{' { stmt } '}'
//! stmt     := instance | chain | node            one per line, or split by ';'
//! node     := WORD { arg } [ block ]             size 44mm x 34mm
//! instance := WORD ':' WORD [ '(' args ')' ] [ block ]     rled: Res(1k)
//! chain    := elem '--' elem { '--' elem }       mcu.out(led) -- rled: Res(1k) -- GND
//! elem     := path | instance
//! path     := WORD [ '(' args ')' ] { '.' NAME [ '(' args ')' ] }
//! ```
//!
//! A NAME is whatever a datasheet calls a pin: `1B`, `4A`, or `"D+"` in quotes.
//!
//! A wire goes on in the next line when that line starts with `--`.

use nihilo_ir::{Diag, Diags, Quantity, Span, Unit, number_len};

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub span: Span,
    pub kind: StmtKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    Node(Node),
    Instance(Instance),
    Chain(Vec<Elem>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub head: Word,
    pub args: Vec<Arg>,
    pub block: Option<Vec<Stmt>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    pub name: Word,
    pub ty: Word,
    pub args: Vec<Arg>,
    pub block: Option<Vec<Stmt>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Elem {
    Path(Path),
    Instance(Instance),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub segs: Vec<Seg>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub name: Word,
    pub call: Option<Vec<Arg>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    /// `volts: 16V` inside parentheses.
    pub name: Option<Word>,
    pub value: Value,
    /// A number as it is written: `1B` is one byte, and the name of a pin.
    pub digits: Option<String>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(Quantity),
    Str(String),
    Path(Path),
    /// `a..b`; either end may be missing.
    Range(Option<Quantity>, Option<Quantity>),
    /// `"a".."b"`
    Between(String, String),
    List(Vec<Arg>),
    /// `/` and `@` and the like, kept for the few statements that use them.
    Sym(&'static str),
}

impl Node {
    /// `use a/b c/d`: the paths, each with the place where it starts. Hands
    /// anything else to `bad`.
    pub fn package_paths(&self, mut bad: impl FnMut(&Arg)) -> Vec<(String, Span)> {
        let mut out: Vec<(String, Span)> = Vec::new();
        let mut joined = false;
        for a in &self.args {
            match (&a.value, a.word(), out.last_mut()) {
                (Value::Sym("/"), ..) => joined = true,
                (_, Some(w), Some((path, _))) if joined => {
                    path.push('/');
                    path.push_str(w);
                    joined = false;
                }
                (_, Some(w), _) => {
                    out.push((w.to_string(), a.span.clone()));
                    joined = false;
                }
                _ => bad(a),
            }
        }
        out
    }
}

impl Path {
    /// `a.b.c` when no segment carries a call.
    pub fn dotted(&self) -> Option<String> {
        let mut out = String::new();
        for (i, s) in self.segs.iter().enumerate() {
            if s.call.is_some() {
                return None;
            }
            if i > 0 {
                out.push('.');
            }
            out.push_str(&s.name.text);
        }
        Some(out)
    }
    /// The word, if this is a single plain word.
    pub fn word(&self) -> Option<&str> {
        match self.segs.as_slice() {
            [Seg { name, call: None }] => Some(&name.text),
            _ => None,
        }
    }
}

impl Arg {
    pub fn word(&self) -> Option<&str> {
        match &self.value {
            Value::Path(p) => p.word(),
            _ => None,
        }
    }
    /// What it says where a pin or a pad is named: there nothing is a number.
    pub fn called(&self) -> Option<&str> {
        self.word().or(self.digits.as_deref()).or(self.str())
    }
    pub fn num(&self) -> Option<Quantity> {
        match self.value {
            Value::Num(q) => Some(q),
            _ => None,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match &self.value {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Word(String),
    /// With the text it was read from.
    Num(Quantity, String),
    /// It begins like a number and is none, and what is wrong with it.
    Digits(String, String),
    Str(String),
    /// With a `$` in it, and whether it stands where only names do. Gone once `repeat` is written out.
    Held(String, bool),
    Sym(&'static str),
    Newline,
    Eof,
}

struct Lexed {
    tok: Tok,
    span: Span,
}

const SYMBOLS: &[&str] = &["--", "..", "{", "}", "(", ")", "[", "]", ",", ":", ";", ".", "@", "/", "="];

fn lex(file: &str, text: &str, diags: &mut Diags) -> Vec<Lexed> {
    let chars: Vec<char> = text.chars().collect();
    let (mut i, mut line, mut col) = (0usize, 1u32, 1u32);
    let mut out: Vec<Lexed> = Vec::new();
    let span = |l0: u32, c0: u32, l1: u32, c1: u32| Span { file: file.to_string(), line: l0, col: c0, end_line: l1, end_col: c1 };
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    // CR LF counts at its LF; CR alone ends a line, too.
    let ends = |i: usize| chars[i] == '\n' || chars[i] == '\r' && chars.get(i + 1) != Some(&'\n');
    // Some editors put a mark for the byte order in front of the text.
    if chars.first() == Some(&'\u{feff}') {
        i = 1;
    }
    while i < chars.len() {
        let c = chars[i];
        let (l0, c0) = (line, col);
        if ends(i) {
            out.push(Lexed { tok: Tok::Newline, span: span(l0, c0, l0, c0 + 1) });
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            col += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && !ends(i) {
                i += 1;
            }
            continue;
        }
        if c == '"' {
            let mut s = String::new();
            i += 1;
            col += 1;
            let mut closed = false;
            while i < chars.len() && !ends(i) {
                let c = chars[i];
                i += 1;
                col += 1;
                match c {
                    '"' => {
                        closed = true;
                        break;
                    }
                    '\\' => {
                        let e = chars.get(i).copied();
                        i += 1;
                        col += 1;
                        match e {
                            Some('n') => s.push('\n'),
                            Some('r') => s.push('\r'),
                            Some('t') => s.push('\t'),
                            Some('0') => s.push('\0'),
                            Some(e @ ('"' | '\\')) => s.push(e),
                            _ => diags.push(
                                Diag::error("L002", "unknown escape in string")
                                    .at(&span(line, col - 2, line, col))
                                    .help("use \\n, \\r, \\t, \\0, \\\" or \\\\"),
                            ),
                        }
                    }
                    c => s.push(c),
                }
            }
            let sp = span(l0, c0, line, col);
            if !closed {
                diags.push(Diag::error("L001", "string is not closed on this line").at(&sp));
            }
            out.push(Lexed { tok: Tok::Str(s), span: sp });
            continue;
        }
        // After the first, a name in a path may start with a digit: `diode/1n4148w`, `u.1B`.
        let in_path =
            matches!(out.last(), Some(l) if matches!(l.tok, Tok::Sym("/" | ".")) && (l.span.end_line, l.span.end_col) == (line, col));
        let signed = c == '-' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit());
        if (c.is_ascii_digit() || signed) && !in_path {
            let mut j = i + 1;
            if c == '0' && matches!(chars.get(i + 1), Some('x' | 'X')) {
                j += 1;
                while j < chars.len() && chars[j].is_ascii_hexdigit() {
                    j += 1;
                }
                let sp = span(l0, c0, l0, c0 + (j - i) as u32);
                let digits: String = chars[i + 2..j].iter().collect();
                match u32::from_str_radix(&digits, 16) {
                    Ok(v) => out.push(Lexed { tok: Tok::Num(Quantity::new(v as f64, Unit::One), chars[i..j].iter().collect()), span: sp }),
                    Err(_) => diags.push(Diag::error("L003", "bad hexadecimal number").at(&sp)),
                }
                col += (j - i) as u32;
                i = j;
                continue;
            }
            let ahead: String = chars[i..].iter().take(64).take_while(|c| c.is_ascii()).collect();
            j = i + number_len(&ahead);
            while j < chars.len() && (is_word(chars[j]) || matches!(chars[j], '%' | '°')) {
                j += 1;
            }
            // `246C/W`, `500Nm/rad`: a slash belongs to the number if a unit comes of it.
            if chars.get(j) == Some(&'/') {
                let end = (j + 1..chars.len()).find(|k| !is_word(chars[*k])).unwrap_or(chars.len());
                let whole: String = chars[i..end].iter().collect();
                if end > j + 1 && Quantity::parse(&whole).is_ok() {
                    j = end;
                }
            }
            let word: String = chars[i..j].iter().collect();
            let sp = span(l0, c0, l0, c0 + (j - i) as u32);
            match Quantity::parse(&word) {
                Ok(q) => out.push(Lexed { tok: Tok::Num(q, word), span: sp }),
                Err(e) => out.push(Lexed { tok: Tok::Digits(word, e), span: sp }),
            }
            col += (j - i) as u32;
            i = j;
            continue;
        }
        // `lamp$n+1`, `$n*400mm`: only `repeat` knows how much that is.
        let counts = |k: usize| chars.get(k) == Some(&'$') && chars.get(k + 1).is_some_and(|c| c.is_alphabetic());
        if c.is_alphabetic() || c == '_' || (in_path && c.is_ascii_digit()) || counts(i) {
            let mut held = counts(i);
            let mut j = if held { held_end(&chars, i, in_path) } else { i + 1 };
            while j < chars.len() {
                let inner_dash = chars[j] == '-' && (chars.get(j + 1).copied().is_some_and(is_word) || counts(j + 1));
                if counts(j) {
                    held = true;
                    j = held_end(&chars, j, true);
                } else if is_word(chars[j]) || inner_dash {
                    j += 1;
                } else {
                    break;
                }
            }
            let word: String = chars[i..j].iter().collect();
            let tok = if held { Tok::Held(word, in_path) } else { Tok::Word(word) };
            out.push(Lexed { tok, span: span(l0, c0, l0, c0 + (j - i) as u32) });
            col += (j - i) as u32;
            i = j;
            continue;
        }
        let sym = SYMBOLS.iter().find(|s| s.chars().enumerate().all(|(k, sc)| chars.get(i + k) == Some(&sc)));
        match sym {
            Some(s) => {
                let n = s.len();
                out.push(Lexed { tok: Tok::Sym(s), span: span(l0, c0, l0, c0 + n as u32) });
                i += n;
                col += n as u32;
            }
            None => {
                diags.push(Diag::error("L004", format!("unexpected character `{c}`")).at(&span(l0, c0, l0, c0 + 1)));
                i += 1;
                col += 1;
            }
        }
    }
    out.push(Lexed { tok: Tok::Eof, span: span(line, col, line, col) });
    out
}

// ---------------------------------------------------------------------------

/// So many times at the most, for one `repeat` and for those in each other: nobody means more, and a mistyped number must not fill the memory.
const MOST_TIMES: i64 = 10_000;

/// Where `$n+1` or `$r*400mm+$n*20mm-10mm` ends that begins at `i` with a `$`. In a name `$r-$n` are two with a dash between them.
fn held_end(chars: &[char], i: usize, a_name: bool) -> usize {
    let run = |from: usize| chars[from..].iter().position(|c| !(c.is_alphanumeric() || *c == '_')).map_or(chars.len(), |n| from + n);
    let digit = |k: usize| chars.get(k).is_some_and(char::is_ascii_digit);
    let number = |from: usize| {
        let end = run(from);
        if chars.get(end) == Some(&'.') && digit(end + 1) { run(end + 1) } else { end }
    };
    let mut j = i;
    loop {
        // Here stands `$r` or a number.
        j = if chars[j] == '$' { run(j + 1) } else { number(j) };
        if chars.get(j) == Some(&'*') && digit(j + 1) {
            j = number(j + 1);
        }
        let more = matches!(chars.get(j), Some('+' | '-'));
        let counts = !a_name && chars.get(j + 1) == Some(&'$') && chars.get(j + 2).is_some_and(|c| c.is_alphabetic());
        if !(more && (digit(j + 1) || counts)) {
            return j;
        }
        j += 1;
    }
}

/// The number that `$r*400mm+$n*20mm-10mm` stands for.
fn counted(text: &str, now: &[(String, i64)]) -> Result<Quantity, String> {
    let mut out: Option<Quantity> = None;
    let mut rest = text;
    let mut sign = 1.0;
    loop {
        let end = rest.find(['+', '-']).unwrap_or(rest.len());
        let q = term(&rest[..end], now)?;
        out = Some(match out {
            None => q,
            Some(sum) if sum.unit == q.unit => Quantity::new(sum.value + sign * q.value, q.unit),
            Some(_) => return Err(format!("`{text}` adds two things of different kinds")),
        });
        if end == rest.len() {
            return Ok(out.unwrap_or(q));
        }
        sign = if rest[end..].starts_with('-') { -1.0 } else { 1.0 };
        rest = &rest[end + 1..];
    }
}

/// `$n`, `$n*400mm` or `10mm`
fn term(text: &str, now: &[(String, i64)]) -> Result<Quantity, String> {
    let Some(held) = text.strip_prefix('$') else { return Quantity::parse(text) };
    let (name, by) = held.split_once('*').map_or((held, None), |(name, by)| (name, Some(by)));
    let Some((_, n)) = now.iter().rev().find(|(known, _)| known == name) else {
        return Err(match now.is_empty() {
            true => format!("`${name}` stands in no `repeat`"),
            false => format!("no `repeat` around `${name}` counts with it"),
        });
    };
    let Some(by) = by else { return Ok(Quantity::new(*n as f64, Unit::One)) };
    let step = Quantity::parse(by)?;
    // What has a zero of its own, as degrees Celsius have, is no multiple of anything.
    if step.unit == Unit::Celsius {
        return Err(format!("`{by}` is no step"));
    }
    Ok(Quantity::new(*n as f64 * step.value, step.unit))
}

/// `lamp$n+1` is a name, `$n*400mm` alone a number.
fn told(text: &str, a_name: bool, now: &[(String, i64)]) -> Result<Tok, String> {
    if text.starts_with('$') && !a_name {
        let q = counted(text, now)?;
        let digits = if q.unit == Unit::One { q.value.to_string() } else { q.to_string() };
        return Ok(Tok::Num(q, digits));
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < chars.len() {
        if chars[i] != '$' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let end = held_end(&chars, i, true);
        let one: String = chars[i..end].iter().collect();
        let q = counted(&one, now)?;
        if q.unit != Unit::One || q.value < 0.0 || q.value.fract() != 0.0 {
            return Err(format!("`{one}` is {q} here, and a name takes 0, 1, 2, .."));
        }
        out += &q.value.to_string();
        i = end;
    }
    Ok(Tok::Word(out))
}

/// Writes out what stands in `repeat n 1..60 { .. }`, so that nobody behind it has to know of it.
struct Unroller<'a> {
    toks: &'a [Lexed],
    out: Vec<Lexed>,
    now: Vec<(String, i64)>,
    times: i64,
    diags: &'a mut Diags,
}

impl Unroller<'_> {
    fn wrong(&mut self, at: &Span, text: String) {
        // Once, not for every round.
        if !self.diags.0.iter().any(|d| d.code == "L014" && d.span.as_ref() == Some(at)) {
            let help = "`repeat n 1..8 { lamp$n: Lamp }` makes lamp1 to lamp8; numbers are `$n`, `$n+1` or `$n*40mm-10mm`";
            self.diags.push(Diag::error("L014", text).at(at).help(help));
        }
    }

    fn whole(&mut self, i: usize) -> Option<i64> {
        let q = match &self.toks[i].tok {
            Tok::Num(q, _) => *q,
            Tok::Held(text, false) => match counted(text, &self.now) {
                Ok(q) => q,
                Err(why) => {
                    self.wrong(&self.toks[i].span.clone(), why);
                    return None;
                }
            },
            _ => return None,
        };
        (q.unit == Unit::One && q.value.fract() == 0.0 && q.value.abs() < 1e9).then_some(q.value as i64)
    }

    fn tokens(&mut self, mut i: usize, end: usize) {
        while i < end {
            let at = |k: usize| self.toks[..end].get(i + k).map(|t| &t.tok);
            let begins = i == 0 || matches!(self.toks[i - 1].tok, Tok::Newline | Tok::Sym(";" | "{" | "}"));
            // A part may have a pin of this name.
            if begins && matches!(at(0), Some(Tok::Word(w)) if w == "repeat") && !matches!(at(1), Some(Tok::Sym(_)) | None) {
                i = self.repeat(i, end);
                continue;
            }
            let t = &self.toks[i];
            let tok = match &t.tok {
                Tok::Held(text, a_name) => match told(text, *a_name, &self.now) {
                    Ok(tok) => tok,
                    Err(why) => {
                        self.wrong(&t.span, why);
                        Tok::Word(text.replace('$', ""))
                    }
                },
                tok => tok.clone(),
            };
            self.out.push(Lexed { tok, span: t.span.clone() });
            i += 1;
        }
    }

    /// From the word `repeat`; what comes back is where the text goes on.
    fn repeat(&mut self, i: usize, end: usize) -> usize {
        let head = self.toks[i].span.clone();
        let line = (i..end).find(|k| matches!(self.toks[*k].tok, Tok::Newline | Tok::Eof | Tok::Sym("{"))).unwrap_or(end);
        let name = if let Tok::Word(w) = &self.toks[i + 1].tok { Some(w.clone()) } else { None };
        let range = line == i + 5 && matches!(self.toks[i + 3].tok, Tok::Sym(".."));
        let ends = if range { self.whole(i + 2).zip(self.whole(i + 4)) } else { None };
        let opens = matches!(self.toks.get(line).map(|t| &t.tok), Some(Tok::Sym("{")));
        // Where the block ends, whatever is wrong with the line.
        let mut depth = 0;
        let close = (line..end).find(|k| {
            match self.toks[*k].tok {
                Tok::Sym("{") => depth += 1,
                Tok::Sym("}") => depth -= 1,
                _ => {}
            }
            depth == 0
        });
        let close = match close {
            Some(k) if opens => k,
            _ if opens => {
                self.diags.push(Diag::error("L012", "`{` is never closed").at(&self.toks[line].span));
                return end;
            }
            _ => {
                self.wrong(&head, "`repeat` needs a name to count with, a range and a block".into());
                return line;
            }
        };
        let (Some(name), Some((from, to))) = (name, ends) else {
            self.wrong(&head, "`repeat` needs a name to count with and a range of whole numbers".into());
            return close + 1;
        };
        if to < from {
            self.wrong(&head, format!("`repeat` counts up, and {to} is less than {from}"));
            return close + 1;
        }
        if self.now.iter().any(|(known, _)| *known == name) {
            self.wrong(&head, format!("the `repeat` around this one counts with `{name}` already"));
            return close + 1;
        }
        for n in from..=to {
            self.times += 1;
            if self.times > MOST_TIMES {
                self.wrong(&head, format!("`repeat` would write something more than {MOST_TIMES} times"));
                break;
            }
            self.now.push((name.clone(), n));
            self.tokens(line + 1, close);
            self.now.pop();
            self.out.push(Lexed { tok: Tok::Newline, span: self.toks[close].span.clone() });
        }
        close + 1
    }
}

/// Whether the front end has to look for either at all.
fn unrolled(toks: Vec<Lexed>, diags: &mut Diags) -> Vec<Lexed> {
    let concerns = |t: &Lexed| match &t.tok {
        Tok::Held(..) => true,
        Tok::Word(w) => w == "repeat",
        _ => false,
    };
    if !toks.iter().any(concerns) {
        return toks;
    }
    let mut u = Unroller { toks: &toks, out: Vec::new(), now: Vec::new(), times: 0, diags };
    u.tokens(0, toks.len());
    if !matches!(u.out.last(), Some(Lexed { tok: Tok::Eof, .. })) {
        let span = toks[toks.len() - 1].span.clone();
        u.out.push(Lexed { tok: Tok::Eof, span });
    }
    u.out
}

// ---------------------------------------------------------------------------

struct Parser<'a> {
    toks: Vec<Lexed>,
    pos: usize,
    diags: &'a mut Diags,
    /// Blocks, lists and calls around the present token.
    depth: usize,
    /// In the definition of a part, which is full of names that others chose.
    in_part: bool,
    /// Opening braces of blocks that hold a statement indented no deeper than
    /// the line the block began in. When a closing brace is missing it is most
    /// likely that of the first one.
    suspects: Vec<Span>,
    /// For the token of each `(` the one behind the `)` that belongs to it, 0 where there
    /// is none.
    behind: Vec<usize>,
}

const MAX_DEPTH: usize = 64;

/// Statements that mean nothing without a block.
const WITH_BLOCK: &[&str] = &[
    "device",
    "module",
    "part",
    "scenario",
    "harness",
    "board",
    "enclosure",
    "limits",
    "safety",
    "when",
    "evolve",
    "layout",
    "outline",
    "rules",
    "source",
    "function",
    "rating",
    "model",
    "behavior",
    "mcu",
    "solid",
    "assembly",
    "mount",
    "lens",
    "turned",
    "machine",
    "link",
    "joint",
    "rod",
    "cable",
];

/// And these may have one.
const MAY_HAVE_BLOCK: &[&str] = &["before", "cell", "accessory", "mate", "map", "port", "at", "plate", "cut", "gear", "stop", "footprint"];

/// Whether anybody reads the block of a statement that begins with this word.
pub fn takes_block(word: &str) -> bool {
    WITH_BLOCK.contains(&word) || MAY_HAVE_BLOCK.contains(&word)
}

type PResult<T> = Result<T, Diag>;

pub fn parse(file: &str, text: &str, diags: &mut Diags) -> Vec<Stmt> {
    let before = diags.0.len();
    let toks = lex(file, text, diags);
    let toks = unrolled(toks, diags);
    let mut behind = vec![0; toks.len()];
    let mut open = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        match t.tok {
            Tok::Sym("(") => open.push(i),
            Tok::Sym(")") => open.pop().into_iter().for_each(|from| behind[from] = i + 1),
            _ => {}
        }
    }
    let mut p = Parser { toks, pos: 0, diags, depth: 0, in_part: false, suspects: Vec::new(), behind };
    let stmts = p.stmts(None);
    debug_assert!(matches!(p.peek(), Tok::Eof));
    // That there are too many to show has no place, and stands at the end.
    diags.0[before..].sort_by_key(|d| d.span.as_ref().map_or((u32::MAX, 0), |s| (s.line, s.col)));
    stmts
}

fn join(a: &Span, b: &Span) -> Span {
    Span { file: a.file.clone(), line: a.line, col: a.col, end_line: b.end_line, end_col: b.end_col }
}

impl Parser<'_> {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }
    fn peek_at(&self, n: usize) -> &Tok {
        &self.toks[(self.pos + n).min(self.toks.len() - 1)].tok
    }
    fn span(&self) -> Span {
        self.toks[self.pos].span.clone()
    }
    fn prev_span(&self) -> Span {
        self.toks[self.pos.saturating_sub(1)].span.clone()
    }
    fn advance(&mut self) {
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
    }
    fn is(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(t) if *t == s)
    }
    fn eat(&mut self, s: &str) -> bool {
        let hit = self.is(s);
        if hit {
            self.advance();
        }
        hit
    }
    fn skip_newlines(&mut self) {
        while matches!(self.peek(), Tok::Newline) {
            self.advance();
        }
    }
    fn describe(&self) -> String {
        match self.peek() {
            Tok::Word(w) => format!("`{w}`"),
            Tok::Num(_, text) | Tok::Digits(text, _) | Tok::Held(text, _) => format!("`{text}`"),
            Tok::Str(_) => "a string".into(),
            Tok::Sym(s) => format!("`{s}`"),
            Tok::Newline => "end of line".into(),
            Tok::Eof => "end of file".into(),
        }
    }
    fn unexpected(&self, wanted: &str) -> Diag {
        if let Tok::Digits(_, why) = self.peek() {
            return no_number(why, &self.span());
        }
        Diag::error("L010", format!("expected {wanted}, found {}", self.describe())).at(&self.span())
    }

    /// Column of the first token in the line of token `i`.
    fn indent(&self, i: usize) -> u32 {
        let first = self.toks[..i].iter().rposition(|t| matches!(t.tok, Tok::Newline)).map_or(0, |n| n + 1);
        self.toks[first].span.col
    }

    /// Parses statements up to the closing brace (not consumed) or end of file.
    /// `open` is the token that opened this block.
    fn stmts(&mut self, open: Option<usize>) -> Vec<Stmt> {
        let indent = open.map(|i| self.indent(i));
        let mut out = Vec::new();
        loop {
            while matches!(self.peek(), Tok::Newline) || self.is(";") {
                self.advance();
            }
            match self.peek() {
                Tok::Eof => return out,
                Tok::Sym("}") if open.is_some() => return out,
                Tok::Sym("}") => {
                    let d = Diag::error("L011", "`}` without a matching `{`").at(&self.span());
                    self.diags.push(d);
                    self.advance();
                    continue;
                }
                _ => {}
            }
            if let (Some(i), Some(indent)) = (open, indent)
                && self.span().line != self.toks[i].span.line
                && self.span().col <= indent
                && self.indent(self.pos) == self.span().col
            {
                self.suspects.push(self.toks[i].span.clone());
            }
            match self.stmt() {
                Ok(s) => {
                    out.push(s);
                    let ends = matches!(self.peek(), Tok::Newline | Tok::Eof | Tok::Sym(";" | "}"));
                    if !ends {
                        let d = self.unexpected("end of statement").help("put each statement on its own line or separate them with `;`");
                        self.diags.push(d);
                        self.recover();
                    }
                }
                Err(d) => {
                    self.diags.push(d);
                    self.recover();
                }
            }
        }
    }

    /// Skips to the end of the statement, stepping over whole blocks.
    fn recover(&mut self) {
        let mut depth = 0;
        loop {
            match self.peek() {
                Tok::Eof => return,
                Tok::Newline | Tok::Sym(";") if depth == 0 => return,
                Tok::Sym("}") if depth == 0 => return,
                Tok::Sym("{") => depth += 1,
                Tok::Sym("}") => depth -= 1,
                _ => {}
            }
            self.advance();
        }
    }

    fn word(&mut self, what: &str) -> PResult<Word> {
        if let Tok::Word(w) = self.peek() {
            let w = Word { text: w.clone(), span: self.span() };
            self.advance();
            Ok(w)
        } else {
            Err(self.unexpected(what))
        }
    }

    fn stmt(&mut self) -> PResult<Stmt> {
        let start = self.span();
        // Look ahead: is this the first element of a chain or an instance?
        let is_instance = matches!((self.peek(), self.peek_at(1)), (Tok::Word(_), Tok::Sym(":")));
        if is_instance || self.path_then_dashes() {
            let first = self.elem()?;
            if !self.chain_continues() {
                return match first {
                    Elem::Instance(i) => Ok(Stmt { span: join(&start, &self.prev_span()), kind: StmtKind::Instance(i) }),
                    Elem::Path(_) => Err(self.unexpected("`--`")),
                };
            }
            let mut elems = vec![first];
            while self.chain_continues() {
                self.skip_newlines();
                let dashes = self.span();
                self.advance();
                if matches!(self.peek(), Tok::Newline | Tok::Eof | Tok::Sym(";" | "}")) {
                    return Err(Diag::error("L010", "this wire ends nowhere")
                        .at(&dashes)
                        .help("to go on in the next line, begin that line with `--`"));
                }
                elems.push(self.elem()?);
            }
            return Ok(Stmt { span: join(&start, &self.prev_span()), kind: StmtKind::Chain(elems) });
        }
        let head = self.word("a statement")?;
        // A name of something that has parts, and no `--` behind it. A statement never goes on with a dot.
        if matches!(self.peek(), Tok::Sym(".")) {
            let help = format!("`{}` is no statement; a wire has two ends: `{}.. -- other.PIN`", head.text, head.text);
            return Err(Diag::error("L010", "this leads to nothing").at(&start).help(help));
        }
        let mut args = Vec::new();
        loop {
            match self.peek() {
                Tok::Newline | Tok::Eof | Tok::Sym(";" | "}" | "{") => break,
                Tok::Sym(",") => self.advance(),
                _ => args.push(self.arg(false)?),
            }
        }
        let around = self.in_part;
        self.in_part |= head.text == "part";
        let block = if WITH_BLOCK.contains(&head.text.as_str()) { self.due_block(&head).map(Some) } else { self.block() };
        self.in_part = around;
        let block = block?;
        Ok(Stmt { span: join(&start, &self.prev_span()), kind: StmtKind::Node(Node { head, args, block }) })
    }

    /// The block of a statement that has one. Where the brace was forgotten but
    /// indented lines follow, they are taken for it, so that there is one
    /// complaint and not one for every line.
    fn due_block(&mut self, head: &Word) -> PResult<Vec<Stmt>> {
        let mut n = 0;
        while matches!(self.peek_at(n), Tok::Newline) {
            n += 1;
        }
        if matches!(self.peek_at(n), Tok::Sym("{")) {
            self.skip_newlines();
        }
        if let Some(b) = self.block()? {
            return Ok(b);
        }
        self.diags.push(
            Diag::error("L010", format!("`{}` needs a block", head.text))
                .at(&head.span)
                .help(format!("`{} .. {{` with the closing `}}` on a line of its own", head.text)),
        );
        let here = self.pos.saturating_sub(1);
        let next = &self.toks[(self.pos + n).min(self.toks.len() - 1)];
        if n > 0 && !matches!(next.tok, Tok::Eof | Tok::Sym("}")) && next.span.col > self.indent(here) {
            let stmts = self.stmts(Some(here));
            self.eat("}");
            return Ok(stmts);
        }
        Ok(Vec::new())
    }

    /// `--` here, or first thing on a following line.
    fn chain_continues(&self) -> bool {
        let mut n = 0;
        while matches!(self.peek_at(n), Tok::Newline) {
            n += 1;
        }
        matches!(self.peek_at(n), Tok::Sym("--"))
    }

    /// Whether the tokens ahead read as `path --`.
    fn path_then_dashes(&self) -> bool {
        let mut n = 0;
        loop {
            if !matches!(self.peek_at(n), Tok::Word(_)) && !(n > 0 && matches!(self.peek_at(n), Tok::Str(_))) {
                return false;
            }
            n += 1;
            if matches!(self.peek_at(n), Tok::Sym("(")) {
                match self.behind[self.pos + n] {
                    0 => return false,
                    behind => n = behind - self.pos,
                }
            }
            if matches!(self.peek_at(n), Tok::Sym(".")) {
                n += 1;
                continue;
            }
            while matches!(self.peek_at(n), Tok::Newline) {
                n += 1;
            }
            return matches!(self.peek_at(n), Tok::Sym("--"));
        }
    }

    fn block(&mut self) -> PResult<Option<Vec<Stmt>>> {
        if !self.is("{") {
            return Ok(None);
        }
        self.deeper()?;
        let open = self.pos;
        self.advance();
        let stmts = self.stmts(Some(open));
        self.depth -= 1;
        if !self.eat("}") {
            // Whatever is open around this block is so only because of it.
            if !self.diags.0.iter().any(|d| d.code == "L012") {
                let at = self.suspects.first().unwrap_or(&self.toks[open].span).clone();
                self.diags.push(Diag::error("L012", "`{` is never closed").at(&at));
            }
        }
        Ok(Some(stmts))
    }

    fn deeper(&mut self) -> PResult<()> {
        if self.depth == MAX_DEPTH {
            return Err(Diag::error("L013", format!("nested more than {MAX_DEPTH} levels deep")).at(&self.span()));
        }
        self.depth += 1;
        Ok(())
    }

    fn elem(&mut self) -> PResult<Elem> {
        if matches!((self.peek(), self.peek_at(1)), (Tok::Word(_), Tok::Sym(":"))) {
            let name = self.word("a name")?;
            self.advance(); // :
            let ty = self.word("a part or module type")?;
            let args = if self.is("(") { self.call()? } else { Vec::new() };
            let block = self.block()?;
            return Ok(Elem::Instance(Instance { name, ty, args, block }));
        }
        Ok(Elem::Path(self.path()?))
    }

    fn path(&mut self) -> PResult<Path> {
        let start = self.span();
        let mut segs = Vec::new();
        loop {
            let name = match self.peek() {
                Tok::Str(s) if !segs.is_empty() => {
                    let name = Word { text: s.clone(), span: self.span() };
                    self.advance();
                    name
                }
                _ => self.word("a name")?,
            };
            let call = if self.is("(") { Some(self.call()?) } else { None };
            segs.push(Seg { name, call });
            if !self.eat(".") {
                break;
            }
        }
        Ok(Path { segs, span: join(&start, &self.prev_span()) })
    }

    /// Parenthesised, comma-separated arguments; line breaks are free inside.
    fn call(&mut self) -> PResult<Vec<Arg>> {
        self.advance(); // (
        self.args_until(")")
    }

    fn args_until(&mut self, close: &'static str) -> PResult<Vec<Arg>> {
        self.deeper()?;
        let args = self.args_inside(close);
        self.depth -= 1;
        args
    }

    fn args_inside(&mut self, close: &'static str) -> PResult<Vec<Arg>> {
        let mut args = Vec::new();
        loop {
            self.skip_newlines();
            if self.eat(close) {
                return Ok(args);
            }
            args.push(self.arg(true)?);
            self.skip_newlines();
            if !self.is(close) && !self.eat(",") {
                return Err(self.unexpected(&format!("`,` or `{close}`")));
            }
        }
    }

    fn arg(&mut self, named_ok: bool) -> PResult<Arg> {
        let start = self.span();
        let name = if named_ok && matches!((self.peek(), self.peek_at(1)), (Tok::Word(_), Tok::Sym(":"))) {
            let w = self.word("a name")?;
            self.advance();
            Some(w)
        } else {
            None
        };
        let mut digits = None;
        let value = match self.peek() {
            Tok::Num(q, text) => {
                let (q, text) = (*q, text.clone());
                self.advance();
                if self.eat("..") {
                    Value::Range(Some(q), self.range_end())
                } else {
                    digits = Some(text);
                    Value::Num(q)
                }
            }
            Tok::Digits(text, why) => {
                let is_name = (self.in_part || name.is_some()) && text.chars().all(|c| c.is_alphanumeric() || c == '_');
                let (word, d) = (Word { text: text.clone(), span: self.span() }, no_number(why, &self.span()));
                self.advance();
                if is_name {
                    Value::Path(Path { span: word.span.clone(), segs: vec![Seg { name: word, call: None }] })
                } else {
                    self.diags.push(d);
                    Value::Num(Quantity::new(0.0, Unit::One))
                }
            }
            Tok::Sym("..") => {
                self.advance();
                let end = self.range_end().ok_or_else(|| self.unexpected("the end of the range"))?;
                Value::Range(None, Some(end))
            }
            Tok::Str(s) => {
                let s = s.clone();
                self.advance();
                // `"busy.png" ..20` is a text and a range of its own.
                let goes_on = !matches!(self.peek_at(1), Tok::Num(..)) && self.eat("..");
                if goes_on { Value::Between(s, self.text()?) } else { Value::Str(s) }
            }
            Tok::Word(_) => Value::Path(self.path()?),
            Tok::Sym("[") => {
                self.advance();
                Value::List(self.args_until("]")?)
            }
            Tok::Sym(s @ ("/" | "@" | "=")) => {
                let s = *s;
                self.advance();
                Value::Sym(s)
            }
            _ => return Err(self.unexpected("a value")),
        };
        Ok(Arg { name, value, digits, span: join(&start, &self.prev_span()) })
    }

    fn text(&mut self) -> PResult<String> {
        let Tok::Str(s) = self.peek() else { return Err(self.unexpected("a string")) };
        let s = s.clone();
        self.advance();
        Ok(s)
    }

    fn range_end(&mut self) -> Option<Quantity> {
        let q = match self.peek() {
            Tok::Num(q, _) => *q,
            Tok::Digits(_, why) => {
                let d = no_number(why, &self.span());
                self.diags.push(d);
                Quantity::new(0.0, Unit::One)
            }
            _ => return None,
        };
        self.advance();
        Some(q)
    }
}

fn no_number(why: &str, at: &Span) -> Diag {
    Diag::error("L003", why).at(at).help(
        "write a number with an optional prefix and unit: 10k, 4.7uF, 3.3V, 25C, 44mm. \
         Names start with a letter, for example V3V3",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(src: &str) -> Vec<Stmt> {
        let mut d = Diags::default();
        let s = parse("t.nhl", src, &mut d);
        assert!(d.0.is_empty(), "{:#?}", d.0);
        s
    }

    fn codes(src: &str) -> Vec<String> {
        let mut d = Diags::default();
        parse("t.nhl", src, &mut d);
        d.0.into_iter().map(|d| d.code).collect()
    }

    #[test]
    fn three_statement_forms() {
        let s = ok("size 44mm x 34mm\nusb: UsbC\nmcu.out(led) -- r: Res(1k, volts: 50V) -- GND\n");
        assert!(matches!(&s[0].kind, StmtKind::Node(n) if n.head.text == "size" && n.args.len() == 3));
        assert!(matches!(&s[1].kind, StmtKind::Instance(i) if i.name.text == "usb" && i.ty.text == "UsbC"));
        let StmtKind::Chain(c) = &s[2].kind else { panic!() };
        assert_eq!(c.len(), 3);
        let Elem::Instance(r) = &c[1] else { panic!() };
        assert_eq!(r.args[1].name.as_ref().unwrap().text, "volts");
    }

    /// Whatever is repeated reads as if somebody had written it out.
    #[test]
    fn repeat_is_the_same_as_written_out() {
        fn plain(stmts: &[Stmt]) -> String {
            let text = format!("{stmts:?}");
            let mut out = String::new();
            let mut rest = text.as_str();
            while let Some(i) = rest.find("Span {") {
                out += &rest[..i];
                rest = &rest[i + rest[i..].find('}').unwrap() + 1..];
            }
            out + rest
        }
        let same = |short: &str, long: &str| assert_eq!(plain(&ok(short)), plain(&ok(long)), "{short}");
        same("repeat n 1..3 { lamp$n: Lamp($n) }", "lamp1: Lamp(1); lamp2: Lamp(2); lamp3: Lamp(3)");
        same(
            "a {\nrepeat n 1..2 {\n put bar$n at $n*400mm-10mm 0mm\n wire c$n from bar$n/j.$n to bar$n+1/j\n}\n}",
            "a {\nput bar1 at 390mm 0mm\nwire c1 from bar1/j.1 to bar2/j\nput bar2 at 790mm 0mm\nwire c2 from bar2/j.2 to bar3/j\n}",
        );
        same(
            "repeat r 1..2 { repeat n 1..2 { set x$r-$n/a.b $r*20+$n-20 $r*2V-$n*1V+3V } }",
            "set x1-1/a.b 1 4V; set x1-2/a.b 2 3V; set x2-1/a.b 21 6V; set x2-2/a.b 22 5V",
        );
        same("repeat i 0..1 { repeat k 1..$i+1 { x$i_$k: R } }".replace("$i_", "$i-").as_str(), "x0-1: R; x1-1: R; x1-2: R");
        same(
            "repeat n 2..3 { a -- r$n: Res(1k) -- $nb }".replace("$nb", "b$n-1").as_str(),
            "a -- r2: Res(1k) -- b1; a -- r3: Res(1k) -- b2",
        );
        // A pin and a text are left alone.
        same("repeat: R\nsay \"$n\"", "repeat: R\nsay \"$n\"");
    }

    #[test]
    fn repeat_that_cannot_be_written_out() {
        for bad in [
            "a$n: R",
            "a $n",
            "repeat n { a }",
            "repeat n 1..x { a }",
            "repeat n 3..1 { a$n }",
            "repeat n 1..2.5 { a }",
            "repeat n 1..2\n",
            "repeat n 1..2 { a$m }",
            "repeat n 1..2 { a $n*20mm+1V }",
            "repeat n 1..2 { a $n*20C }",
            "repeat n 1..2 { a$n-5 }",
            "repeat n 1..2 { repeat n 1..2 { a$n } }",
            "repeat n 1..99999999 { a$n }",
            "repeat n 1..999 { repeat m 1..999 { a$n } }",
        ] {
            assert_eq!(codes(bad), ["L014"], "{bad}");
        }
        assert_eq!(codes("repeat n 1..2 { a$n"), ["L012"]);
    }

    #[test]
    fn chains_span_lines() {
        let s = ok("a -- b\n  -- c\n\n  // still the same wire\n  -- d\nsize 3mm\n");
        assert_eq!(s.len(), 2);
        assert!(matches!(&s[0].kind, StmtKind::Chain(c) if c.len() == 4));
        // A wire never takes hold of the next statement.
        let mut d = Diags::default();
        let s = parse("t.nhl", "a -- b --\n\nc -- d\n", &mut d);
        assert_eq!(s.len(), 1);
        assert_eq!((d.0.len(), d.0[0].code.as_str(), d.0[0].span.as_ref().unwrap().col), (1, "L010", 8));
    }

    #[test]
    fn a_pin_by_itself_is_told_to_want_a_second_end() {
        for alone in ["mcu.uart(serial)\n", "mcu.VDD\na -- b\n"] {
            let mut d = Diags::default();
            parse("t.nhl", alone, &mut d);
            assert_eq!((d.0.len(), d.0[0].code.as_str()), (1, "L010"), "{d:?}");
            assert!(d.0[0].help.as_deref().is_some_and(|h| h.contains("`mcu.. -- other.PIN`")), "{d:?}");
        }
    }

    /// `(code, line)` of every complaint.
    fn places(src: &str) -> Vec<(String, u32)> {
        let mut d = Diags::default();
        parse("t.nhl", src, &mut d);
        d.0.into_iter().map(|d| (d.code, d.span.unwrap().line)).collect()
    }

    #[test]
    fn a_missing_brace_is_reported_where_it_is_missing() {
        let whole = "device D {\n    board {\n        size 3mm\n    }\n    limits { x }\n}\nscenario s for 1s {\n    y\n}\n";
        assert!(ok(whole).len() == 2);
        let one = |code: &str, line| vec![(code.to_string(), line)];
        assert_eq!(places(&whole.replace("board {", "board")), one("L010", 2));
        assert_eq!(places(&whole.replace("for 1s {", "for 1s")), one("L010", 7));
        assert_eq!(places(&whole.replace("    }\n", "")), one("L012", 2));
        assert_eq!(places(&whole.replace("}\nscenario", "scenario")), one("L012", 1));
        assert_eq!(places("device D {\n    limits\n    a -- b\n}\n"), one("L010", 2));
        // The brace may stand in the next line.
        assert_eq!(ok("device D\n{\n    size 3mm\n}\n").len(), 1);
    }

    #[test]
    fn nesting_has_an_end() {
        for (open, close) in [("a {", "}"), ("a [", "]"), ("a (", ")")] {
            let mut d = Diags::default();
            parse("t.nhl", &format!("{}{}", open.repeat(20_000), close.repeat(20_000)), &mut d);
            assert!(d.0.iter().any(|d| d.code == "L013" || d.code == "L010"), "{open}");
        }
        assert!(places(&format!("x {}{}", "[".repeat(65), "]".repeat(65)))[0].0 == "L013");
        assert!(places(&format!("x {}{}", "[".repeat(64), "]".repeat(64))).is_empty());
    }

    #[test]
    fn blocks_ranges_lists_and_hex() {
        let s = ok("part X {\n  pin A4, B9 VBUS passive; operating 1.08V..3.6V\n  vary r in [1k, 2k]; address 0x44\n  tj ..125C\n}\n");
        let StmtKind::Node(n) = &s[0].kind else { panic!() };
        let b = n.block.as_ref().unwrap();
        assert_eq!(b.len(), 5);
        let StmtKind::Node(op) = &b[1].kind else { panic!() };
        assert!(matches!(op.args[0].value, Value::Range(Some(a), Some(b)) if a.value == 1.08 && b.value == 3.6));
        let StmtKind::Node(ad) = &b[3].kind else { panic!() };
        assert_eq!(ad.args[0].num().unwrap().value, 68.0);
        let StmtKind::Node(tj) = &b[4].kind else { panic!() };
        assert!(matches!(tj.args[0].value, Value::Range(None, Some(q)) if q.value == 125.0));
    }

    #[test]
    fn path_with_call_in_the_middle() {
        let s = ok("mcu.uart(link).tx -- j.TX\n");
        let StmtKind::Chain(c) = &s[0].kind else { panic!() };
        let Elem::Path(p) = &c[0] else { panic!() };
        assert_eq!(p.segs.len(), 3);
        assert!(p.segs[1].call.is_some());
        assert_eq!(p.dotted(), None);
    }

    #[test]
    fn reports_and_recovers() {
        // Every line has its own mistake; the parser must see all of them.
        let c = codes("r: Res(1kk)\ns \"abc\n) x\na -- \n\nok 1\n");
        assert_eq!(c, ["L003", "L001", "L010", "L010"], "{c:?}");
        assert_eq!(codes("a { b"), ["L012"]);
        assert_eq!(codes("}"), ["L011"]);
    }

    #[test]
    fn spans_are_character_columns() {
        let mut d = Diags::default();
        parse("t.nhl", "brief \"温度\" $", &mut d);
        assert_eq!((d.0[0].span.as_ref().unwrap().line, d.0[0].span.as_ref().unwrap().col), (1, 12));
    }
}
