//! `nihilo parts`: parts by what they are and by what they stand.

use crate::{Context, Done, Outcome, fail};
use nihilo_ir::{Diag, Diags, ElementKind, Lifecycle, PartDef, PinKind, Quantity, Range, Sourcing, Unit, format_si};
use nihilo_lang::{PackageInfo, PartInfo, Project, closest, describe};
use serde_json::{Map, Value, json};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// More than this nobody reads.
const MOST: usize = 50;
/// Prices are compared as they are for so many, if nobody says for how many.
const PIECES: u32 = 100;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Parts {
    /// Words and conditions, all of which must hold, in quotes: "transistor volts>=60V amps>=20A". Words are looked for, from their beginning, in class, package, type, order number, maker, footprint, interfaces and description. Conditions compare (= < <= > >=) a rating (volts, amps, peak-amps, watts, theta-ja, junction, ambient, esd-hbm, esd-contact), the supply it runs from (supply=3.3V; `volts` is its upper end for a part that names no other), what a regulator gives (output=5V), its price (usd<0.10) or a number of its catalog (value=10uH, dcr<=50mohm)
    what: String,
    /// Compares the prices for so many pieces
    #[arg(long, value_name = "N", default_value_t = PIECES, value_parser = clap::value_parser!(u32).range(1..))]
    #[serde(default = "pieces")]
    #[schemars(range(min = 1))]
    count: u32,
}

fn pieces() -> u32 {
    PIECES
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Less,
    AtMost,
    Is,
    AtLeast,
    More,
}

/// The longer ones first: `>=` begins with `>`.
const OPS: [(&str, Op); 5] = [(">=", Op::AtLeast), ("<=", Op::AtMost), (">", Op::More), ("<", Op::Less), ("=", Op::Is)];

#[derive(Debug)]
struct Condition {
    name: String,
    op: Op,
    to: Quantity,
}

/// What a part says about one of its numbers: from where to where, and in which unit.
type Numbers = BTreeMap<String, (Range, Unit)>;

struct Product {
    package: String,
    ty: String,
    brief: String,
    /// How a source writes it.
    written: String,
    footprint: String,
    source: Sourcing,
    /// Whether an order pays for a feeder because of it.
    feeder: bool,
    numbers: Numbers,
    /// By which one asks for it, `value` and the like.
    params: Vec<String>,
    /// What of it no scenario shows.
    unsimulated: Option<&'static str>,
    /// Lower case; what words are looked for in.
    words: String,
}

impl Parts {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let (words, conditions) = read(&self.what)?;
        let project = ctx.project().unwrap_or_else(|_| Project::detached());
        let mut all = Vec::new();
        let mut broken = Diags::default();
        for path in project.registry.paths() {
            match describe(&project, path) {
                Ok(info) => info.parts.iter().filter(|p| !p.def.is_virtual()).for_each(|p| products(&info, p, self.count, &mut all)),
                // One package that cannot be read hides itself only, and says so.
                Err(why) => broken.0.extend(why.0),
            }
        }
        for c in &conditions {
            known(c, &all)?;
        }
        for w in &words {
            misspelt(w, &all)?;
        }
        let named: Vec<Product> = all.into_iter().filter(|p| words.iter().all(|w| begins(&p.words, &plain(w)) || p.is_worth(w))).collect();
        let mut silent = 0;
        let mut found = Vec::new();
        for p in named {
            match conditions.iter().map(|c| c.holds(&p)).collect::<Option<Vec<bool>>>() {
                None => silent += 1,
                Some(all) if all.iter().all(|x| *x) => found.push(p),
                Some(_) => {}
            }
        }
        // The cheapest first; whose price is unknown comes last.
        let usd = |p: &Product| price(&p.source, self.count).unwrap_or(f64::INFINITY);
        found.sort_by(|a, b| usd(a).total_cmp(&usd(b)).then_with(|| (&a.package, &a.written).cmp(&(&b.package, &b.written))));
        let text = tell(&found, silent, &conditions, self.count);
        let parts: Vec<Value> = found.iter().take(MOST).map(Product::json).collect();
        Ok(Outcome { text, result: json!({ "found": found.len(), "silent": silent, "parts": parts }), diags: broken, ..Outcome::default() })
    }
}

/// `load-switch` and `Load switch` are the same words.
fn plain(text: &str) -> String {
    text.to_lowercase().replace('-', " ")
}

/// Whether a word of the text begins like this: `fuse` is no part of `Littelfuse`.
fn begins(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| !text[..at].ends_with(char::is_alphanumeric))
}

/// Splits what was asked into words and conditions. `volts >= 60V` is one condition, too.
fn read(what: &str) -> Result<(Vec<String>, Vec<Condition>), Diags> {
    let mut joined = what.to_string();
    for sign in ["<", ">", "="] {
        let parts: Vec<&str> = joined.split(sign).map(str::trim).collect();
        joined = parts.join(sign);
    }
    let (mut words, mut conditions) = (Vec::new(), Vec::new());
    for piece in joined.split_whitespace() {
        let sign = OPS.iter().filter_map(|(s, op)| Some((piece.find(s)?, *s, *op))).min_by_key(|(at, s, _)| (*at, usize::MAX - s.len()));
        let Some((at, sign, op)) = sign else {
            words.push(piece.to_string());
            continue;
        };
        let (name, number) = (&piece[..at], &piece[at + sign.len()..]);
        let help = "write the name, the sign and a number with its unit: `volts>=60V`";
        if name.is_empty() {
            return wrong(format!("`{piece}` does not say what to compare"), help);
        }
        match Quantity::parse(number) {
            Ok(to) => conditions.push(Condition { name: name.to_lowercase(), op, to }),
            Err(why) => return wrong(format!("`{piece}`: {why}"), help),
        }
    }
    if words.is_empty() && conditions.is_empty() {
        return wrong("nothing is asked for".into(), "for example `nihilo parts \"transistor volts>=60V amps>=20A\"`");
    }
    Ok((words, conditions))
}

fn wrong<T>(message: String, help: &str) -> Result<T, Diags> {
    Err(Diags(vec![Diag::error("E021", message).help(help)]))
}

/// A word that no part has, but almost: what was meant is no question of what the registry holds.
fn misspelt(word: &str, all: &[Product]) -> Result<(), Diags> {
    let asked = plain(word);
    if all.iter().any(|p| begins(&p.words, &asked) || p.is_worth(word)) {
        return Ok(());
    }
    let there: BTreeSet<&str> = all.iter().flat_map(|p| p.words.split(|c: char| !c.is_alphanumeric())).filter(|w| !w.is_empty()).collect();
    match closest(&asked, there) {
        Some(near) => {
            fail(Diag::error("E010", format!("no part has the word `{word}`")).help(format!("did you mean `{near}`?"))).map(|_| ())
        }
        None => Ok(()),
    }
}

/// Somebody has such a number, and in that unit.
fn known(c: &Condition, all: &[Product]) -> Result<(), Diags> {
    let mut units: Vec<Unit> = all.iter().filter_map(|p| p.numbers.get(&c.name)).map(|(_, u)| *u).collect();
    units.sort();
    units.dedup();
    if units.is_empty() {
        let names: BTreeSet<&str> = all.iter().flat_map(|p| p.numbers.keys()).map(String::as_str).collect();
        let help = match closest(&c.name, names.iter().copied()) {
            Some(near) => format!("did you mean `{near}`?"),
            None => format!("there are {}", names.into_iter().collect::<Vec<_>>().join(", ")),
        };
        return fail(Diag::error("E010", format!("no part has a number called `{}`", c.name)).help(help)).map(|_| ());
    }
    if units.iter().any(|u| fits(c.to, *u)) {
        return Ok(());
    }
    let nouns: Vec<&str> = units.iter().map(|u| u.noun()).collect();
    wrong(format!("`{}` is {}, not {}", c.name, nouns.join(" or "), c.to), "give the number with its unit: `volts>=60V`")
}

/// A price may stand without its unit; nothing else may.
fn fits(q: Quantity, unit: Unit) -> bool {
    q.unit == unit || (q.unit == Unit::One && unit == Unit::Usd)
}

impl Product {
    /// Whether a word is a number with its unit, such as `22uF`, and the part is asked for by just that.
    fn is_worth(&self, word: &str) -> bool {
        let Ok(q) = Quantity::parse(word) else { return false };
        let is = |name: &String| Condition { name: name.clone(), op: Op::Is, to: q }.holds(self) == Some(true);
        q.unit != Unit::One && self.params.iter().any(is)
    }
}

impl Condition {
    /// `None` if the part does not say. Of a range, `>=` asks for its upper end, `<=` for its lower one,
    /// and `=` whether it holds the number.
    fn holds(&self, p: &Product) -> Option<bool> {
        let (r, unit) = p.numbers.get(&self.name)?;
        if !fits(self.to, *unit) {
            return None;
        }
        let v = self.to.value;
        // A row of a catalog and a number typed by hand differ in the last digit.
        let near = |a: f64| (a - v).abs() <= 1e-9 * a.abs().max(v.abs());
        Some(match self.op {
            Op::Less => r.min < v && !near(r.min),
            Op::AtMost => r.min < v || near(r.min),
            Op::Is => (r.min <= v && v <= r.max) || near(r.min) || near(r.max),
            Op::AtLeast => r.max > v || near(r.max),
            Op::More => r.max > v && !near(r.max),
        })
    }
}

/// Every product of a part: each row of its catalog, or the part alone.
fn products(info: &PackageInfo, p: &PartInfo, count: u32, out: &mut Vec<Product>) {
    let linear = p.elements.iter().flatten().any(|e| e.kind == ElementKind::Ldo);
    let mut add = |def: &PartDef, source: &Sourcing, row: Option<&nihilo_lang::RowInfo>| {
        let mut numbers = ratings(def);
        for (name, q) in row.iter().flat_map(|r| &r.numbers) {
            numbers.entry(name.clone()).or_insert((Range::new(q.value, q.value), q.unit));
        }
        if let Some(usd) = price(source, count) {
            numbers.insert("usd".into(), (Range::new(usd, usd), Unit::Usd));
        }
        let footprint =
            row.and_then(|r| r.footprint.clone()).or_else(|| def.footprints.first().map(|f| f.name.clone())).unwrap_or_default();
        // An order number tells one row from the others, whatever else the part is asked for by.
        let written = if row.is_some() { format!("{}(mpn: \"{}\")", def.name, source.mpn) } else { def.name.clone() };
        let class = json!(def.class);
        let mut words = vec![class.as_str().unwrap_or_default(), &info.path, &info.brief, &def.name, &def.brief];
        words.extend([source.mpn.as_str(), &source.maker, &footprint]);
        words.extend(source.lcsc.as_deref());
        words.extend(def.ports.iter().map(|x| x.interface.name()));
        words.extend(def.functions.iter().map(|x| x.interface.name()));
        words.extend(linear.then_some("ldo linear regulator"));
        words.extend(row.iter().flat_map(|r| &r.texts).map(String::as_str));
        let words = plain(&words.join("\n"));
        out.push(Product {
            package: info.path.clone(),
            ty: def.name.clone(),
            brief: def.brief.clone(),
            written,
            footprint,
            source: source.clone(),
            feeder: nihilo_fab::needs_feeder(def, source),
            numbers,
            params: p.params.iter().map(|x| x.name.clone()).collect(),
            unsimulated: p.unsimulated,
            words,
        });
    };
    if p.rows.is_empty() {
        return add(&p.def, &p.source, None);
    }
    for (i, (row, (_, source))) in p.numbers.iter().zip(&p.rows).enumerate() {
        add(p.variants.get(i).unwrap_or(&p.def), source, Some(row));
    }
}

fn ratings(d: &PartDef) -> Numbers {
    let r = &d.ratings;
    // A limit is met by whatever lies below it, so only its upper end counts.
    let one = |v: Option<f64>| v.map(|v| Range::new(v, v));
    let supply = |p: &nihilo_ir::PinDef| p.operating.filter(|_| p.kind == PinKind::PowerIn);
    let input = d.pins.iter().find_map(supply);
    // Of two supplies the higher one is what somebody looks for: that of the motor, not that of the logic beside it.
    let highest = d.pins.iter().filter_map(supply).map(|r| r.max).max_by(f64::total_cmp);
    let all = [
        ("volts", one(r.volts.or(highest)), Unit::Volt),
        ("amps", one(r.amps), Unit::Ampere),
        ("peak-amps", one(r.peak_amps), Unit::Ampere),
        ("watts", one(r.watts), Unit::Watt),
        ("theta-ja", one(r.theta_ja), Unit::CelsiusPerWatt),
        ("junction", r.junction_c, Unit::Celsius),
        ("ambient", r.ambient_c, Unit::Celsius),
        ("esd-hbm", one(r.esd_hbm_volts), Unit::Volt),
        ("esd-contact", one(r.esd_contact_volts), Unit::Volt),
        ("esd-bus", one(r.esd_bus_volts), Unit::Volt),
        // The first supply is the one that a part is named by.
        ("supply", input, Unit::Volt),
        ("output", d.pins.iter().find_map(|p| p.operating.filter(|_| p.kind == PinKind::PowerOut)), Unit::Volt),
    ];
    all.into_iter().filter_map(|(n, r, u)| Some((n.to_string(), (r?, u)))).collect()
}

/// What the maker says of its future, unless it has one.
pub fn aged(s: &Sourcing) -> Option<&'static str> {
    match s.lifecycle {
        Lifecycle::Active => None,
        Lifecycle::NotRecommended => Some("not recommended for new designs"),
        Lifecycle::Obsolete => Some("no longer made"),
    }
}

fn price(s: &Sourcing, count: u32) -> Option<f64> {
    s.price_usd.iter().rev().find(|(q, _)| *q <= count).or(s.price_usd.first()).map(|(_, usd)| *usd)
}

impl Product {
    fn json(&self) -> Value {
        let numbers: Map<String, Value> = self
            .numbers
            .iter()
            .map(|(n, (r, _))| (n.clone(), if r.min.total_cmp(&r.max) == Ordering::Equal { json!(r.max) } else { json!(ends(r)) }))
            .collect();
        json!({
            "package": self.package, "type": self.ty, "write": self.written, "brief": self.brief, "footprint": self.footprint,
            "maker": self.source.maker, "mpn": self.source.mpn, "lcsc": self.source.lcsc, "basic": self.source.basic,
            "feeder_usd": if self.feeder { nihilo_fab::FEEDER_USD } else { 0.0 },
            "numbers": numbers, "unsimulated": self.unsimulated, "lifecycle": self.source.lifecycle,
        })
    }
}

/// An end that is not given is `null`; JSON has no infinity.
fn ends(r: &Range) -> [Option<f64>; 2] {
    [r.min, r.max].map(|v| v.is_finite().then_some(v))
}

fn show((r, unit): &(Range, Unit)) -> String {
    match ends(r) {
        [Some(a), Some(b)] if a.total_cmp(&b) != Ordering::Equal => format!("{}..{}", format_si(a, *unit), format_si(b, *unit)),
        [None, Some(b)] | [Some(b), _] => format_si(b, *unit),
        [None, None] => String::new(),
    }
}

fn tell(found: &[Product], silent: usize, conditions: &[Condition], count: u32) -> String {
    let mut s = String::new();
    let shown = &found[..found.len().min(MOST)];
    let wide = |f: fn(&Product) -> usize| shown.iter().map(f).max().unwrap_or(0);
    let (package, written, footprint) =
        (wide(|p| p.package.chars().count()), wide(|p| p.written.chars().count()), wide(|p| p.footprint.chars().count()));
    for p in shown {
        // What was asked for comes first, then what everybody wants to know.
        let mut names: Vec<&str> = conditions.iter().map(|c| c.name.as_str()).collect();
        names.extend(p.params.iter().map(String::as_str).chain(["output", "volts", "amps", "watts"]));
        let mut seen = BTreeSet::new();
        names.retain(|n| *n != "usd" && seen.insert(*n));
        let mut numbers: Vec<String> = names.iter().filter_map(|n| Some(format!("{n} {}", show(p.numbers.get(*n)?)))).collect();
        numbers.extend(p.feeder.then(|| "a feeder".into()));
        numbers.extend(p.unsimulated.map(String::from));
        numbers.extend(aged(&p.source).map(String::from));
        let usd = price(&p.source, count).map_or("no price".into(), |usd| format!("${usd:.4}"));
        let line = format!("{:package$}  {:written$}  {:footprint$}  {usd:8}  {}", p.package, p.written, p.footprint, numbers.join(", "));
        let _ = writeln!(s, "{}", line.trim_end());
    }
    if found.is_empty() {
        s.push_str("no part of the registry is like that\n");
    }
    if found.len() > MOST {
        let _ = writeln!(s, "and {} more: ask for more", found.len() - MOST);
    }
    if silent > 0 {
        let _ = writeln!(s, "{silent} more do not say one of these numbers");
    }
    if !found.is_empty() {
        let _ = writeln!(
            s,
            "\nprices are for {count}, as the registry has them; `nihilo explain <package>` shows a part and the day of its price"
        );
        if shown.iter().any(|p| p.feeder) {
            let _ = writeln!(
                s,
                "a feeder is {} USD on every order, however many devices, for a part that the assembler does not keep on its line",
                nihilo_fab::FEEDER_USD
            );
        }
    }
    s
}
