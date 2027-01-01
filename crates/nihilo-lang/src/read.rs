//! Small helpers that turn syntax into checked values with useful complaints.

use crate::parser::{Arg, Node, Stmt, StmtKind, Value, Word, takes_block};
use nihilo_ir::{Diag, Diags, Interface, Quantity, Range, Rgb, Span, Unit};
use std::collections::{BTreeMap, BTreeSet};

/// Millimetres from metres without binary dust (0.0318 m is 31.8 mm, not
/// 31.799999999999997).
pub fn mm(metres: f64) -> f64 {
    (metres * 1e9).round() / 1e6
}

pub fn wrong(arg: &Arg, wanted: &str) -> Diag {
    let got = match &arg.value {
        // Not as 100m, which would be metres.
        Value::Num(q) if q.unit == Unit::One => format!("the bare number {}", q.value),
        Value::Num(q) => format!("{q}, {}", q.unit.noun()),
        Value::Str(s) => format!("the text {s:?}"),
        Value::Path(p) => match p.dotted() {
            Some(d) => format!("`{d}`"),
            None => "a call".into(),
        },
        Value::Range(..) => "a range".into(),
        Value::Between(..) => "a range of texts".into(),
        Value::List(_) => "a list".into(),
        Value::Sym(s) => format!("`{s}`"),
    };
    Diag::error("E021", format!("expected {wanted}, found {got}")).at(&arg.span)
}

/// For a quantity of the right kind that is too small.
pub fn too_small(arg: &Arg, wanted: &str, value: f64, unit: Unit) -> Diag {
    Diag::error("E021", format!("expected {wanted}, found {}", Quantity::new(value, unit))).at(&arg.span)
}

/// Checks the unit. A bare number is accepted only for resistances, where
/// `Res(10k)` is how everybody writes it.
pub fn unit_ok(q: Quantity, unit: Unit) -> bool {
    q.unit == unit || (q.unit == Unit::One && unit == Unit::Ohm)
}

fn example(unit: Unit) -> &'static str {
    match unit {
        Unit::Volt => "3.3V",
        Unit::Ampere => "20mA",
        Unit::Watt => "100mW",
        Unit::Ohm => "4.7k",
        Unit::Farad => "100nF",
        Unit::Henry => "10uH",
        Unit::Second => "50ms",
        Unit::Hertz => "400kHz",
        Unit::Metre => "2.5mm",
        Unit::Celsius => "25C",
        Unit::Percent => "1%",
        Unit::Usd => "0.12USD",
        Unit::Byte => "16KiB",
        Unit::Degree => "90deg",
        Unit::CelsiusPerWatt => "250C/W",
        Unit::Baud => "115200baud",
        Unit::Gram => "250g",
        Unit::Newton => "20N",
        Unit::NewtonMetre => "1.5Nm",
        Unit::RadianPerSecond => "300rpm",
        Unit::MetrePerSecond => "0.2m/s",
        Unit::KilogramSquareMetre => "1.2e-3kgm2",
        Unit::SquareMetre => "0.25mm2",
        Unit::NewtonPerMetre => "2000N/m",
        Unit::NewtonMetrePerRadian => "500Nm/rad",
        Unit::NewtonSecondPerMetre => "5Ns/m",
        Unit::NewtonMetreSecond => "0.01Nms/rad",
        Unit::Lux => "300lx",
        Unit::LuxSecond => "16lxs",
        _ => "42",
    }
}

pub fn quantity(arg: &Arg, unit: Unit) -> Result<f64, Diag> {
    match arg.value {
        Value::Num(q) if unit_ok(q, unit) => Ok(q.value),
        _ => Err(wrong(arg, unit.noun()).help(format!("for example `{}`", example(unit)))),
    }
}

pub fn range(arg: &Arg, unit: Unit) -> Result<Range, Diag> {
    let check = |q: &Quantity| unit_ok(*q, unit) || (q.unit == Unit::One && q.value == 0.0);
    match &arg.value {
        Value::Range(a, b) if a.iter().chain(b.iter()).all(check) => {
            let r = Range::new(a.map_or(f64::NEG_INFINITY, |q| q.value), b.map_or(f64::INFINITY, |q| q.value));
            if r.min > r.max {
                return Err(Diag::error("E021", "this range is upside down").at(&arg.span));
            }
            Ok(r)
        }
        _ => Err(wrong(arg, &format!("a range of {}", unit.noun().trim_start_matches("a ").trim_start_matches("an "))).help(format!(
            "for example `0{}..{}`",
            unit.symbol(),
            example(unit)
        ))),
    }
}

/// Reads a node's arguments from left to right.
pub struct Args<'a> {
    node: &'a Node,
    rest: std::slice::Iter<'a, Arg>,
}

impl<'a> Args<'a> {
    pub fn new(node: &'a Node) -> Self {
        Args { node, rest: node.args.iter() }
    }
    pub fn next(&mut self, what: &str) -> Result<&'a Arg, Diag> {
        self.rest.next().ok_or_else(|| Diag::error("E021", format!("`{}` needs {what}", self.node.head.text)).at(&self.node.head.span))
    }
    pub fn peek(&self) -> Option<&'a Arg> {
        self.rest.as_slice().first()
    }
    /// The next argument, which stays where it is.
    pub fn first(&self, what: &str) -> Result<&'a Arg, Diag> {
        self.peek().ok_or_else(|| Diag::error("E021", format!("`{}` needs {what}", self.node.head.text)).at(&self.node.head.span))
    }
    pub fn quantity(&mut self, unit: Unit) -> Result<f64, Diag> {
        quantity(self.next(unit.noun())?, unit)
    }
    /// A quantity that makes no sense unless it is greater than zero.
    pub fn positive(&mut self, unit: Unit) -> Result<f64, Diag> {
        let a = self.next(unit.noun())?;
        match quantity(a, unit)? {
            v if v > 0.0 => Ok(v),
            v => Err(too_small(a, &format!("{} greater than zero", unit.noun()), v, unit)),
        }
    }
    /// A length, returned in millimetres.
    pub fn mm(&mut self) -> Result<f64, Diag> {
        self.quantity(Unit::Metre).map(mm)
    }
    /// A size, returned in millimetres.
    pub fn size(&mut self) -> Result<f64, Diag> {
        self.positive(Unit::Metre).map(mm)
    }
    /// A distance that may be zero, returned in millimetres.
    pub fn gap(&mut self) -> Result<f64, Diag> {
        let a = self.next(Unit::Metre.noun())?;
        match quantity(a, Unit::Metre)? {
            v if v >= 0.0 => Ok(mm(v)),
            v => Err(too_small(a, "a length that is not negative", v, Unit::Metre)),
        }
    }
    /// `3mm x 1.5mm`
    pub fn size2(&mut self) -> Result<(f64, f64), Diag> {
        let w = self.size()?;
        self.eat("x");
        Ok((w, self.size()?))
    }
    /// `at 1mm 0mm`, or the origin.
    pub fn at_or_origin(&mut self) -> Result<(f64, f64), Diag> {
        if self.eat("at") { Ok((self.mm()?, self.mm()?)) } else { Ok((0.0, 0.0)) }
    }
    pub fn range(&mut self, unit: Unit) -> Result<Range, Diag> {
        range(self.next("a range")?, unit)
    }
    pub fn count(&mut self, what: &str) -> Result<u32, Diag> {
        let a = self.next(what)?;
        match a.value {
            Value::Num(q) if q.unit == Unit::One && q.value >= 0.0 && q.value.fract() == 0.0 && q.value <= 4e9 => Ok(q.value as u32),
            _ => Err(wrong(a, what)),
        }
    }
    /// A count of at least one.
    pub fn some(&mut self, what: &str) -> Result<u32, Diag> {
        let at = self.peek();
        match (self.count(what)?, at) {
            (0, Some(a)) => Err(wrong(a, &format!("{what}, at least 1"))),
            (n, _) => Ok(n),
        }
    }
    pub fn word(&mut self, what: &str) -> Result<&'a str, Diag> {
        let a = self.next(what)?;
        a.word().ok_or_else(|| wrong(a, what))
    }
    /// `what` with its article, as in "a pad shape".
    pub fn one_of<T: Copy>(&mut self, what: &str, words: &Words<T>) -> Result<T, Diag> {
        one_of(self.next(what)?, what, words)
    }
    pub fn string(&mut self, what: &str) -> Result<&'a str, Diag> {
        let a = self.next(what)?;
        a.str().ok_or_else(|| wrong(a, what))
    }
    /// `note "Press the screws onto the plate."`: something to tell, on one line.
    pub fn note(&mut self) -> Result<String, Diag> {
        let a = self.next("what to tell, in quotes")?;
        let text = a.str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        text.ok_or_else(|| {
            wrong(a, "what to tell, in quotes")
                .help("for example `note \"The four screws press the board onto the plate, which cools it.\"`")
        })
    }
    /// `"#202020"`
    pub fn colour(&mut self) -> Result<String, Diag> {
        let a = self.next("a colour")?;
        a.str().filter(|c| Rgb::parse(c).is_some()).map(String::from).ok_or_else(|| wrong(a, "a colour such as \"#202020\""))
    }
    /// Takes this word and nothing else.
    pub fn expect(&mut self, word: &str) -> Result<(), Diag> {
        let at = self.next(&format!("`{word}`"))?;
        if at.word() == Some(word) { Ok(()) } else { Err(wrong(at, &format!("`{word}`"))) }
    }
    /// Consumes the next argument if it is exactly this word.
    pub fn eat(&mut self, word: &str) -> bool {
        let hit = self.peek().and_then(Arg::word) == Some(word);
        if hit {
            self.rest.next();
        }
        hit
    }
    pub fn done(&self) -> Result<(), Diag> {
        let head = &self.node.head;
        match self.peek() {
            Some(a) => Err(Diag::error("E021", format!("`{}` takes no further argument here", head.text)).at(&a.span)),
            None => no_block(self.node),
        }
    }
}

/// Nobody would read what stands in it, except where the statement has a block.
pub fn no_block(node: &Node) -> Result<(), Diag> {
    let head = &node.head;
    if node.block.is_none() || takes_block(&head.text) {
        return Ok(());
    }
    let d = Diag::error("E020", format!("`{}` takes no block", head.text)).at(&head.span);
    Err(d.help("write what is in it as statements of their own"))
}

/// Runs `f` for each plain statement in a block, turning errors into
/// diagnostics. `f` returns `Ok(false)` for a statement it does not know.
pub fn each_node<'a>(
    block: &'a [Stmt],
    place: &str,
    known: &[&str],
    diags: &mut Diags,
    mut f: impl FnMut(&'a Node, &'a Span, &mut Diags) -> Result<bool, Diag>,
) {
    for s in block {
        let StmtKind::Node(n) = &s.kind else {
            diags.push(Diag::error("E020", format!("only plain statements are allowed in {place}")).at(&s.span));
            continue;
        };
        match f(n, &s.span, diags) {
            Ok(true) => {}
            Ok(false) => diags.push(unknown(&n.head, place, known)),
            Err(d) => diags.push(d),
        }
    }
}

/// For statements that say one thing: a second one would replace the first without a word.
pub fn once(block: &[Stmt], words: &[&str], diags: &mut Diags) {
    let mut seen = BTreeSet::new();
    for s in block {
        let StmtKind::Node(Node { head, .. }) = &s.kind else { continue };
        if words.contains(&head.text.as_str()) && !seen.insert(&head.text) {
            diags.push(Diag::error("E041", format!("`{}` is given twice", head.text)).at(&head.span).help("keep one of them"));
        }
    }
}

/// Puts what stands in `before NAME { .. }` into each scenario that says `before NAME`, at that place.
pub fn with_beginnings(scenarios: Vec<Node>, beginnings: Vec<Node>, diags: &mut Diags) -> Vec<Node> {
    let mut known: BTreeMap<String, Vec<Stmt>> = BTreeMap::new();
    for n in beginnings {
        let mut a = Args::new(&n);
        let name = a.word("a name").map(str::to_string).and_then(|name| match a.peek() {
            Some(more) => Err(wrong(more, "`{`")),
            None => Ok(name),
        });
        let name = match name {
            Ok(name) => name,
            Err(d) => {
                diags.push(d.help("`before calibrated { at 100ms press zero }`, and in a scenario `before calibrated`"));
                continue;
            }
        };
        let Some(block) = n.block else {
            let d = Diag::error("E021", format!("nothing says what comes `before {name}`")).at(&n.head.span);
            diags.push(d.help("write it in braces; a scenario that begins with it says `before` in its own"));
            continue;
        };
        let (nested, block): (Vec<Stmt>, _) =
            block.into_iter().partition(|s| matches!(&s.kind, StmtKind::Node(inner) if inner.head.text == "before"));
        for s in &nested {
            let d = Diag::error("E020", "one beginning cannot begin with another").at(&s.span);
            diags.push(d.help("a scenario may name several, one after the other"));
        }
        if known.insert(name.clone(), block).is_some() {
            diags.push(Diag::error("E041", format!("`before {name}` is defined twice")).at(&n.head.span));
        }
    }
    let mut out = Vec::new();
    for mut n in scenarios {
        for s in n.block.replace(Vec::new()).unwrap_or_default() {
            let block = n.block.get_or_insert_default();
            let StmtKind::Node(x) = &s.kind else {
                block.push(s);
                continue;
            };
            if x.head.text != "before" {
                block.push(s);
                continue;
            }
            let mut a = Args::new(x);
            let found = a.next("a name").and_then(|arg| {
                let name = arg.word().ok_or_else(|| wrong(arg, "a name"))?;
                known.get(name).ok_or_else(|| {
                    let e = Diag::error("E040", format!("there is no `before {name}`")).at(&arg.span);
                    match closest(name, known.keys().map(String::as_str)) {
                        Some(c) => e.help(format!("did you mean `{c}`?")),
                        None => e.help(format!("write `before {name} {{ .. }}` beside the scenarios")),
                    }
                })
            });
            match found.and_then(|block| a.done().map(|()| block)) {
                // Its own block would say something that no other scenario hears.
                Ok(_) if x.block.is_some() => {
                    let d = Diag::error("E020", "`before` with a block stands beside the scenarios").at(&x.head.span);
                    diags.push(d.help("in a scenario it only names the one that is meant"));
                }
                Ok(shared) => block.extend(shared.iter().cloned()),
                Err(d) => diags.push(d),
            }
        }
        out.push(n);
    }
    out
}

/// The name of the argument that `fill mem "file"` has once the file is read: its bytes as hexadecimal digits.
const HEX: &str = "hex";

/// Reads the files that `fill` and `expect .. shows` name, wherever they stand in these scenarios.
pub fn with_files(scenarios: &mut [Node], read: &dyn Fn(&str) -> Result<Vec<u8>, Diag>, diags: &mut Diags) {
    const HELP: &str = "a file of the project, named from the directory that `nihilo.toml` is in";
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    for n in scenarios {
        // What is in the picture stands behind its name, for that is told.
        let shows = n.args.iter().position(|a| a.word() == Some("shows")).filter(|_| n.head.text == "expect");
        if let Some((at, arg)) = shows.and_then(|i| Some((i + 2, n.args.get(i + 1)?.clone())))
            && let Some(file) = arg.str()
        {
            let bytes = read(file).unwrap_or_else(|d| {
                diags.push(d.at(&arg.span).help(HELP));
                Vec::new()
            });
            let name = Some(Word { text: HEX.into(), span: arg.span.clone() });
            n.args.insert(at, Arg { name, value: Value::Str(hex(&bytes)), ..arg });
        }
        // `at 0s fill mem ".."` and `node 1 fill mem ".."` have the word among their arguments.
        let from = if n.head.text == "fill" { Some(0) } else { n.args.iter().position(|a| a.word() == Some("fill")).map(|i| i + 1) };
        // A part of a unit is more than one of them: `hub/mem`.
        if let Some(arg) = from.and_then(|i| n.args.get_mut(i..)).and_then(|rest| rest.iter_mut().find(|a| a.str().is_some()))
            && let Some(file) = arg.str()
        {
            let bytes = read(file).unwrap_or_else(|d| {
                diags.push(d.at(&arg.span).help(HELP));
                Vec::new()
            });
            arg.value = Value::Str(hex(&bytes));
            arg.name = Some(Word { text: HEX.into(), span: arg.span.clone() });
        }
        let inner = n.block.iter_mut().flatten();
        let inner = inner.filter_map(|s| if let StmtKind::Node(inner) = &mut s.kind { Some(inner) } else { None });
        inner.for_each(|x| with_files(std::slice::from_mut(x), read, diags));
    }
}

/// What several scenarios share is wrong once.
pub fn said_once(diags: &mut Diags) {
    let mut seen: Vec<(String, String, Option<Span>)> = Vec::new();
    diags.0.retain(|d| {
        let key = (d.code.to_string(), d.message.clone(), d.span.clone());
        let new = key.2.is_none() || !seen.contains(&key);
        if new {
            seen.push(key);
        }
        new
    });
}

pub fn unknown(head: &Word, place: &str, known: &[&str]) -> Diag {
    let d = Diag::error("E020", format!("`{}` means nothing in {place}", head.text)).at(&head.span);
    if head.text == "scenario" {
        return d.help("a `scenario` stands on its own, beside the `device` or the `machine`, not in its braces");
    }
    match closest(&head.text, known.iter().copied()) {
        Some(k) => d.help(format!("did you mean `{k}`?")),
        None => d.help(format!("known here: {}", known.join(", "))),
    }
}

/// The bytes of a file that [`with_files`] has read.
pub fn bytes_read(arg: &Arg) -> Option<Vec<u8>> {
    let hex = arg.str().filter(|_| arg.name.as_ref().is_some_and(|n| n.text == HEX))?;
    Some((0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("written by `with_files`")).collect())
}

/// Words that stand for something, in the order they are listed to people.
pub type Words<T> = [(&'static str, T)];

pub fn lookup<T: Copy>(words: &Words<T>, word: &str) -> Option<T> {
    words.iter().find(|(w, _)| *w == word).map(|(_, t)| *t)
}

pub fn listed<T>(words: &Words<T>) -> String {
    words.iter().map(|(w, _)| *w).collect::<Vec<_>>().join(", ")
}

pub fn one_of<T: Copy>(arg: &Arg, what: &str, words: &Words<T>) -> Result<T, Diag> {
    arg.word().and_then(|w| lookup(words, w)).ok_or_else(|| {
        let close = arg.word().and_then(|w| closest(w, words.iter().map(|(w, _)| *w)));
        wrong(arg, what).help(close.map_or_else(|| format!("one of {}", listed(words)), |c| format!("did you mean `{c}`?")))
    })
}

pub fn interface(arg: &Arg, what: &str) -> Result<Interface, Diag> {
    arg.word().and_then(Interface::parse).ok_or_else(|| {
        let names = Interface::ALL.map(Interface::name);
        wrong(arg, what).help(format!("one of {}", names.join(", ")))
    })
}

/// The candidate within a small edit distance, for "did you mean".
pub fn closest<'a>(word: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (word.chars().count() / 3).clamp(1, 3);
    candidates
        .into_iter()
        .map(|c| (distance(&word.to_lowercase(), &c.to_lowercase()), c))
        .filter(|(d, _)| *d <= limit)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c)
}

/// How many letters have to change, to go, to come or to swap with the next one
/// to get from one word to the other.
pub fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut least = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            least[i][j] = if i == 0 || j == 0 {
                i + j
            } else {
                let changed = least[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
                let swapped = i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1];
                let swapped = if swapped { least[i - 2][j - 2] + 1 } else { usize::MAX };
                changed.min(swapped).min(least[i - 1][j] + 1).min(least[i][j - 1] + 1)
            };
        }
    }
    least[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions() {
        assert_eq!(closest("decouplng", ["decoupling", "pull-up"]), Some("decoupling"));
        assert_eq!(closest("xyz", ["decoupling", "pull-up"]), None);
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(distance("decouplnig", "decoupling"), 1);
    }

    #[test]
    fn millimetres_are_clean() {
        assert_eq!(mm(0.0318), 31.8);
        assert_eq!(mm(0.00065), 0.65);
    }
}
