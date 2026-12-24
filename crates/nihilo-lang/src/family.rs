//! Parts of one family differ in numbers and in nothing else: a definition may name a column of
//! its catalog where it needs a number. It is then read once for every row, so that each row is
//! checked like a part of its own.

use crate::parser::{Arg, Node, Stmt, StmtKind, Value};
use crate::partdef::{Catalog, NAMES, ORDERING, PIN_ATTRS, PIN_KINDS, ParamValue, Row, param};
use crate::read::{Args, lookup};
use nihilo_ir::{Diag, Diags, Quantity, Unit};
use std::collections::{BTreeMap, BTreeSet};

/// Statements in which columns count. `model` and `behavior` have names of their own.
const WITH_COLUMNS: &[&str] = &["pin", "cell", "rating", "body", "need", "mass"];

/// Words of `body` and `need` between their numbers.
const KEYWORDS: &[&str] = &["x", "at", "leads", "color", "within"];

pub struct Family<'a> {
    block: &'a [Stmt],
    pub catalog: Catalog,
    /// Of columns that are parameters: a bare number in them is in this unit.
    units: BTreeMap<String, Unit>,
    /// Columns that the definition names.
    pub used: BTreeSet<String>,
}

impl<'a> Family<'a> {
    /// `None` if the definition is the same for every row.
    pub fn new(block: &'a [Stmt], catalog: Catalog) -> Option<Family<'a>> {
        let nodes = || block.iter().filter_map(|s| if let StmtKind::Node(n) = &s.kind { Some(n) } else { None });
        // Those that cannot be read are complained about later.
        let params = nodes().filter(|n| n.head.text == "param").filter_map(|n| param(&mut Args::new(n)).ok());
        let units = params.filter_map(|p| Some((p.name, p.unit?))).collect();
        let mut f = Family { block, catalog, units, used: BTreeSet::new() };
        let named = |n: &Node, used: &mut BTreeSet<String>| {
            used.extend(places(n).into_iter().filter_map(|i| f.column(&n.args[i])).map(String::from))
        };
        let mut used = BTreeSet::new();
        for n in nodes().filter(|n| WITH_COLUMNS.contains(&n.head.text.as_str())) {
            named(n, &mut used);
            n.block.iter().flatten().for_each(|s| {
                if let StmtKind::Node(n) = &s.kind {
                    named(n, &mut used)
                }
            });
        }
        f.used = used;
        (!f.used.is_empty()).then_some(f)
    }

    fn column<'b>(&self, a: &'b Arg) -> Option<&'b str> {
        let is = |w: &&str| self.catalog.columns.iter().any(|c| c == w) && !NAMES.contains(w) && !ORDERING.contains(w);
        a.word().filter(is)
    }

    /// The definition with the numbers of a row. What the row says nothing about is left out,
    /// as if it had not been written.
    pub fn of_row(&self, row: Option<&Row>, diags: &mut Diags) -> Vec<Stmt> {
        let mut with = |s: &Stmt| -> Option<Stmt> {
            let StmtKind::Node(n) = &s.kind else { return Some(s.clone()) };
            if !WITH_COLUMNS.contains(&n.head.text.as_str()) {
                return Some(s.clone());
            }
            let filled = self.fill(n, row);
            if filled.is_none() && n.head.text == "body" {
                let text = "the size of the body is not in the catalog";
                diags.push(Diag::error("E023", text).at(&n.head.span).help("every row needs a number in the columns that `body` names"));
            }
            let mut n = filled?;
            if let Some(b) = &mut n.block {
                let inner = |s: &Stmt| match &s.kind {
                    StmtKind::Node(n) => self.fill(n, row).map(|n| Stmt { kind: StmtKind::Node(n), span: s.span.clone() }),
                    _ => Some(s.clone()),
                };
                *b = b.iter().filter_map(inner).collect();
            }
            Some(Stmt { kind: StmtKind::Node(n), span: s.span.clone() })
        };
        self.block.iter().filter_map(&mut with).collect()
    }

    /// `None` if the row is silent and the statement says nothing without it.
    fn fill(&self, n: &Node, row: Option<&Row>) -> Option<Node> {
        let mut out = n.args.clone();
        let mut silent = Vec::new();
        for i in places(n) {
            let Some(column) = self.column(&n.args[i]) else { continue };
            match row.and_then(|r| r.get(column)) {
                Some(v) => {
                    out[i].value = self.value(column, v);
                    out[i].digits = None;
                }
                None => silent.push(i),
            }
        }
        if silent.is_empty() {
            return Some(Node { args: out, ..n.clone() });
        }
        if n.head.text != "pin" {
            return None;
        }
        // An attribute of a pin goes with all its numbers.
        let begin = attributes(n);
        let gone = |i: usize| {
            let first = *begin.iter().rfind(|k| **k < i)?;
            Some(first..begin.iter().copied().find(|k| *k > i).unwrap_or(n.args.len()))
        };
        let gone: Vec<_> = silent.into_iter().filter_map(gone).collect();
        let kept = out.into_iter().enumerate().filter(|(i, _)| !gone.iter().any(|g| g.contains(i))).map(|(_, a)| a);
        Some(Node { args: kept.collect(), ..n.clone() })
    }

    fn value(&self, column: &str, v: &ParamValue) -> Value {
        match v {
            ParamValue::Num(q) if q.unit == Unit::One => {
                Value::Num(Quantity::new(q.value, self.units.get(column).copied().unwrap_or(Unit::One)))
            }
            ParamValue::Num(q) => Value::Num(*q),
            ParamValue::Text(t) => range(t).unwrap_or_else(|| Value::Str(t.clone())),
        }
    }
}

/// `1.8V..5.5V`, either end may be missing.
fn range(text: &str) -> Option<Value> {
    let (a, b) = text.split_once("..")?;
    let end = |t: &str| if t.trim().is_empty() { Some(None) } else { Quantity::parse(t.trim()).ok().map(Some) };
    match (end(a)?, end(b)?) {
        (None, None) => None,
        (a, b) => Some(Value::Range(a, b)),
    }
}

fn kind_at(n: &Node) -> Option<usize> {
    n.args.iter().position(|a| a.word().and_then(|w| lookup(PIN_KINDS, w)).is_some())
}

/// Where the attributes of a pin begin. What stands behind one that takes a value is that value,
/// even if it is called like an attribute.
fn attributes(n: &Node) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = kind_at(n).map_or(n.args.len(), |k| k + 1);
    while let Some(a) = n.args.get(i) {
        match a.word().filter(|w| PIN_ATTRS.contains(w)) {
            Some("required") => {
                out.push(i);
                i += 1;
            }
            Some(_) => {
                out.push(i);
                i += 2;
            }
            None => i += 1,
        }
    }
    out
}

/// Arguments that are numbers, not names.
fn places(n: &Node) -> Vec<usize> {
    let from = |first: usize| (first..n.args.len()).filter(|i| !KEYWORDS.contains(&n.args[*i].word().unwrap_or_default())).collect();
    match n.head.text.as_str() {
        "pin" => {
            let begin = attributes(n);
            let named =
                |i: &usize| begin.contains(i) || begin.contains(&(i - 1)) && matches!(n.args[i - 1].word(), Some("supply" | "cell"));
            (kind_at(n).map_or(n.args.len(), |k| k + 1)..n.args.len()).filter(|i| !named(i)).collect()
        }
        // `need decoupling VDD 100nF`
        "need" => from(2),
        "cell" | "supply" => Vec::new(),
        _ => from(0),
    }
}
