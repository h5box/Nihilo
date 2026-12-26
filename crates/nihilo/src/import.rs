//! `nihilo import`: the beginning of a package from what somebody has of a part: a symbol and a footprint of KiCad, a
//! `.model` of SPICE. What it cannot take over it names; what no such file says stays open for the datasheet.

use crate::stages::turn;
use crate::{Context, Done, Outcome, fail, settle};
use nihilo_ir::Diag;
use nihilo_lang::{Project, describe};
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Import {
    /// Where the package goes, below `packages/`: my/level
    package: String,
    /// Symbols of KiCad, `.kicad_sym`
    #[arg(long, value_name = "FILE")]
    symbol: PathBuf,
    /// Which of the symbols, for a file that holds several
    #[arg(long, value_name = "NAME")]
    #[serde(default)]
    name: Option<String>,
    /// Footprint of KiCad, `.kicad_mod`
    #[arg(long, value_name = "FILE")]
    footprint: PathBuf,
    /// Text with a `.model` of a diode or of a bipolar transistor
    #[arg(long, value_name = "FILE")]
    #[serde(default)]
    spice: Option<PathBuf>,
}

type Said<T> = Result<T, Diag>;

impl Import {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let project = ctx.project()?;
        let word = |w: &str| {
            w.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
                && w.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        };
        if !self.package.split('/').all(word) {
            let text = format!("`{}` cannot name a package", self.package);
            return fail(Diag::error("E021", text).help("small letters, digits and `-` between slashes, such as `my/level`"));
        }
        if project.registry.get(&self.package).is_some() {
            return fail(Diag::error("E031", format!("there is a package {} already", self.package)).help("choose another name"));
        }
        let mut left = Vec::new();
        let mut symbol = Symbol::read(&text(ctx, &self.symbol)?, self.name.as_deref()).map_err(|d| of_file(d, &self.symbol))?;
        let land = Land::read(&text(ctx, &self.footprint)?, &mut left).map_err(|d| of_file(d, &self.footprint))?;
        let model = match &self.spice {
            None => None,
            Some(file) => Some(model(&text(ctx, file)?, &mut symbol, &mut left).map_err(|d| of_file(d, file))?),
        };
        let written = write(&symbol, &land, model.as_deref(), &mut left);
        let file = format!("packages/{}/package.nhl", self.package);
        {
            let _turn = turn(&project.build_dir());
            settle(&project.root, &[(file.clone(), written.into_bytes())])?;
        }

        // Read as any package is, so that what is said to be open is what the compiler misses.
        let missing = Project::load(&project.root).and_then(|p| describe(&p, &self.package)).err().map_or_else(Vec::new, |d| d.0);
        let mut said = format!("{file}: {} pins, {} pads\n", symbol.pins.len(), land.pads.len());
        for l in &left {
            let _ = writeln!(said, "  look at: {l}");
        }
        for d in &missing {
            let _ = writeln!(said, "  open: {}", d.message);
        }
        said.push_str(
            "\nnext: the datasheet, for no such file has its limits, levels and ratings; docs/PACKAGES.md says how they are written.\n\
             The files have an owner: read their licence before you pass the package on.\n",
        );
        let open: Vec<&str> = missing.iter().map(|d| d.message.as_str()).collect();
        Ok(Outcome { text: said, result: json!({ "file": file, "look_at": left, "open": open }), ..Outcome::default() })
    }
}

fn text(ctx: &Context, file: &std::path::Path) -> Result<String, nihilo_ir::Diags> {
    match std::fs::read(ctx.dir.join(file)) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) => Err(nihilo_ir::Diags(vec![Diag::error("T001", format!("cannot read {}: {e}", file.display()))])),
    }
}

fn of_file(d: Diag, file: &std::path::Path) -> nihilo_ir::Diags {
    let message = format!("{}: {}", file.display(), d.message);
    nihilo_ir::Diags(vec![Diag { message, ..d }])
}

fn wrong(text: impl Into<String>) -> Diag {
    Diag::error("E005", text)
}

// ------------------------------------------------------------------ KiCad

/// A list in brackets: its first word, then words and lists.
#[derive(Debug, Default)]
struct List {
    head: String,
    words: Vec<String>,
    lists: Vec<List>,
}

/// More brackets within each other than any file of KiCad has.
const DEEPEST: usize = 100;

impl List {
    fn read(text: &str) -> Said<List> {
        let mut open = vec![List::default()];
        let mut rest = text.trim_start_matches('\u{feff}').chars().peekable();
        while let Some(c) = rest.next() {
            match c {
                '(' if open.len() > DEEPEST => return Err(wrong("too many brackets within each other")),
                '(' => open.push(List::default()),
                ')' => {
                    let done = open.pop().filter(|_| !open.is_empty()).ok_or_else(|| wrong("a bracket closes that was never opened"))?;
                    open.last_mut().expect("one is left").lists.push(done);
                }
                c if c.is_whitespace() => {}
                c => {
                    let mut word = String::new();
                    if c == '"' {
                        loop {
                            match rest.next() {
                                None => return Err(wrong("a text in quotes has no end")),
                                Some('"') => break,
                                Some('\\') => match rest.next() {
                                    Some('n') => word.push(' '),
                                    other => word.extend(other),
                                },
                                Some(c) => word.push(c),
                            }
                        }
                    } else {
                        word.push(c);
                        while let Some(c) = rest.next_if(|c| !c.is_whitespace() && !matches!(c, '(' | ')' | '"')) {
                            word.push(c);
                        }
                    }
                    // KiCad's own way to write a `/` where its files cannot have one.
                    let word = word.replace("{slash}", "/");
                    let list = open.last_mut().expect("the file itself");
                    if list.head.is_empty() && list.words.is_empty() && list.lists.is_empty() && c != '"' {
                        list.head = word;
                    } else {
                        list.words.push(word);
                    }
                }
            }
        }
        match (open.len(), open.pop()) {
            (1, Some(mut file)) if file.lists.len() == 1 => Ok(file.lists.remove(0)),
            (1, _) => Err(wrong("this is no file of KiCad 6 or newer")),
            _ => Err(wrong("a bracket is never closed: the file is cut off")),
        }
    }

    fn all<'a>(&'a self, head: &'a str) -> impl Iterator<Item = &'a List> {
        self.lists.iter().filter(move |l| l.head == head)
    }
    fn one(&self, head: &str) -> Option<&List> {
        self.lists.iter().find(|l| l.head == head)
    }
    fn word(&self, n: usize) -> &str {
        self.words.get(n).map_or("", String::as_str)
    }
    fn number(&self, n: usize) -> Said<f64> {
        let number = self.word(n).parse::<f64>().ok().filter(|v| v.is_finite() && v.abs() < 1e4);
        number.ok_or_else(|| wrong(format!("`{}` has no number where one belongs", self.head)))
    }
}

#[derive(Debug)]
struct Pin {
    pads: Vec<String>,
    name: String,
    kind: &'static str,
}

#[derive(Debug)]
struct Symbol {
    name: String,
    about: BTreeMap<String, String>,
    pins: Vec<Pin>,
}

impl Symbol {
    fn read(text: &str, wanted: Option<&str>) -> Said<Symbol> {
        let file = List::read(text)?;
        if file.head != "kicad_symbol_lib" {
            return Err(wrong("this holds no symbols of KiCad 6 or newer").help("save the library with a current KiCad"));
        }
        let all: Vec<&List> = file.all("symbol").collect();
        let names = || all.iter().take(20).map(|s| s.word(0)).collect::<Vec<_>>().join(", ");
        let find = |name: &str| all.iter().find(|s| s.word(0) == name).copied();
        let symbol = match (wanted, all.as_slice()) {
            (Some(name), _) => {
                find(name).ok_or_else(|| wrong(format!("there is no symbol `{name}`")).help(format!("it has {}", names())))?
            }
            (None, [one]) => one,
            (None, []) => return Err(wrong("there is no symbol in it")),
            (None, _) => return Err(wrong("it holds several symbols").help(format!("say which with --name: {}", names()))),
        };
        let mut about = BTreeMap::new();
        let mut from = symbol;
        // What is derived from another has that one's pins and what it does not say otherwise.
        for _ in 0..all.len() {
            for p in from.all("property") {
                about.entry(p.word(0).to_string()).or_insert_with(|| p.word(1).to_string());
            }
            let Some(parent) = from.one("extends") else { break };
            from =
                find(parent.word(0)).ok_or_else(|| wrong(format!("the symbol `{}` that it is derived from is missing", parent.word(0))))?;
        }
        let mut pins: Vec<Pin> = Vec::new();
        for unit in from.all("symbol") {
            // NAME_UNIT_STYLE: the second style draws the same pins once more.
            if unit.word(0).rsplit('_').next().is_some_and(|style| style.parse::<u32>().is_ok_and(|s| s > 1)) {
                continue;
            }
            for p in unit.all("pin") {
                let (pad, name) = (p.one("number").map_or("", |l| l.word(0)), p.one("name").map_or("", |l| l.word(0)));
                if pad.is_empty() {
                    return Err(wrong(format!("the pin `{name}` has no number")));
                }
                let name = pin_name(name, pad);
                let kind = kind(p.word(0), &name)?;
                let pad = pad.to_string();
                let joined = |k: &str| matches!(k, "ground" | "power-in" | "power-out" | "no-connect" | "passive");
                match pins.iter_mut().find(|q| q.name == name) {
                    // KiCad's library draws the first pad of a supply as one and those that lie on top of it as passive.
                    Some(q) if joined(q.kind) && joined(kind) && (q.kind == kind || q.kind == "passive" || kind == "passive") => {
                        if q.kind == "passive" {
                            q.kind = kind;
                        }
                        q.pads.push(pad);
                    }
                    // Two outputs of the same name are two outputs.
                    Some(_) => pins.push(Pin { name: format!("{name}_{pad}"), pads: vec![pad], kind }),
                    None => pins.push(Pin { name, pads: vec![pad], kind }),
                }
            }
        }
        match pins.is_empty() {
            true => Err(wrong(format!("the symbol `{}` has no pins", symbol.word(0)))),
            false => Ok(Symbol { name: symbol.word(0).to_string(), about, pins }),
        }
    }
}

/// `~{RESET}` is a RESET that acts when it is low.
fn pin_name(name: &str, pad: &str) -> String {
    let name = name.replace("~{", "n").replace('}', "").replace('.', "_");
    match name.trim() {
        "" | "~" => format!("P{pad}"),
        n => n.split_whitespace().collect::<Vec<_>>().join("_"),
    }
}

fn kind(word: &str, name: &str) -> Said<&'static str> {
    const GROUNDS: &[&str] = &["GND", "VSS", "AGND", "DGND", "PGND", "SGND", "GNDA", "GNDD", "VSSA", "GNDPAD", "EP", "PAD", "0V"];
    Ok(match word {
        "power_in" if GROUNDS.contains(&name.to_uppercase().as_str()) => "ground",
        "power_in" => "power-in",
        "power_out" => "power-out",
        "input" => "input",
        "output" => "output",
        "bidirectional" | "tri_state" => "bidir",
        "open_collector" => "open-drain",
        "no_connect" => "no-connect",
        "passive" | "free" | "unspecified" | "open_emitter" => "passive",
        other => return Err(wrong(format!("the pin `{name}` is of a kind `{other}` that KiCad does not have"))),
    })
}

#[derive(Debug)]
struct Land {
    name: String,
    /// Lines as a package has them.
    lines: Vec<String>,
    pads: Vec<Placed>,
}

/// Middle and size in millimetres.
#[derive(Debug)]
struct Placed {
    /// Its own in the package, where no two pads have the same.
    name: String,
    /// KiCad's, by which a pin finds it.
    number: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// 0.000001 mm is nothing, and `-0` is 0.
fn mm(v: f64) -> String {
    format!("{}mm", (v * 1e6).round() / 1e6 + 0.0)
}

impl Land {
    fn read(text: &str, left: &mut Vec<String>) -> Said<Land> {
        let file = List::read(text)?;
        if file.head != "footprint" && file.head != "module" {
            return Err(wrong("this is no footprint of KiCad"));
        }
        let name = file.word(0).rsplit(':').next().unwrap_or_default().to_string();
        let mut land = Land { name, lines: Vec::new(), pads: Vec::new() };
        // The large ones first and the other side last: what belongs to a pad for heat may stand in the file before it.
        let mut pads: Vec<(bool, f64, &List)> = Vec::new();
        for p in file.all("pad") {
            let size = p.one("size").ok_or_else(|| wrong(format!("pad `{}` has no size", p.word(0))))?;
            let behind = p.one("layers").is_some_and(|l| l.words.iter().any(|l| l == "B.Cu"));
            pads.push((behind, size.number(0)? * size.number(1)?, p));
        }
        pads.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
        for (_, _, p) in pads {
            land.pad(p, left)?;
        }
        if land.pads.is_empty() {
            return Err(wrong("it has no pads"));
        }
        // Lines, and the rectangle around them, for a courtyard is hardly ever anything else.
        let mut edge: Option<[f64; 4]> = None;
        for l in file.lists.iter().filter(|l| l.one("layer").is_some_and(|l| l.word(0) == "F.CrtYd")) {
            if !matches!(l.head.as_str(), "fp_line" | "fp_rect" | "fp_poly") {
                left.push(format!("a `{}` of the courtyard is left out", l.head));
                continue;
            }
            let points = l
                .lists
                .iter()
                .filter(|p| matches!(p.head.as_str(), "start" | "end"))
                .chain(l.one("pts").into_iter().flat_map(|p| p.all("xy")));
            for p in points {
                let (x, y) = (p.number(0)?, -p.number(1)?);
                let e = edge.get_or_insert([x, y, x, y]);
                *e = [e[0].min(x), e[1].min(y), e[2].max(x), e[3].max(y)];
            }
        }
        if let Some([left, bottom, right, top]) = edge.filter(|e| e[2] > e[0] && e[3] > e[1]) {
            let (x, y) = ((left + right) / 2.0, (bottom + top) / 2.0);
            land.lines.push(format!("courtyard {} x {} at {} {}", mm(right - left), mm(top - bottom), mm(x), mm(y)));
        }
        Ok(land)
    }

    /// Whether a pad of this number lies there already.
    fn covered(&self, number: &str, x: f64, y: f64) -> bool {
        self.pads.iter().any(|q| q.number == number && (x - q.x).abs() <= q.w / 2.0 && (y - q.y).abs() <= q.h / 2.0)
    }

    fn pad(&mut self, p: &List, left: &mut Vec<String>) -> Said<()> {
        let (name, way, shape) = (p.word(0), p.word(1), p.word(2));
        let (Some(at), Some(size)) = (p.one("at"), p.one("size")) else {
            return Err(wrong(format!("pad `{name}` has no place or no size")));
        };
        let (x, y, mut w, mut h) = (at.number(0)?, -at.number(1)?, size.number(0)?, size.number(1)?);
        let turned = if at.words.len() > 2 { at.number(2)?.rem_euclid(180.0) } else { 0.0 };
        let mut drill = match p.one("drill") {
            None => None,
            Some(d) if d.word(0) == "oval" => Some((d.number(1)?, if d.words.len() > 2 { d.number(2)? } else { d.number(1)? })),
            Some(d) if d.words.is_empty() => None,
            Some(d) => Some((d.number(0)?, d.number(0)?)),
        };
        if turned == 90.0 {
            (w, h) = (h, w);
            drill = drill.map(|(a, b)| (b, a));
        } else if turned != 0.0 && !(shape == "circle" && drill.is_none_or(|(a, b)| a == b)) {
            return Err(wrong(format!("pad `{name}` is turned by {turned} degrees, and here a pad lies along or across")));
        }
        let hole = drill.map(|(a, b)| if a == b { mm(a) } else { format!("{} x {}", mm(a), mm(b)) });
        let place = format!("at {} {}", mm(x), mm(y));
        if way == "np_thru_hole" {
            let Some(hole) = hole else { return Err(wrong("a hole has no drill")) };
            self.lines.push(format!("hole {hole} {place}"));
            return Ok(());
        }
        let layers = p.one("layers").map_or(&[][..], |l| &l.words);
        let on = |layer: &str| layers.iter().any(|l| l == layer || l.strip_prefix('*') == layer.strip_prefix('F') && l.starts_with('*'));
        if !on("F.Cu") && !layers.iter().any(|l| l == "F&B.Cu") {
            if layers.iter().any(|l| l == "B.Cu") {
                if self.covered(name, x, y) {
                    left.push(format!("the copper for heat on the other side below pad `{name}` is left out"));
                    return Ok(());
                }
                return Err(wrong(format!("pad `{name}` lies on the other side of the board")));
            }
            left.push(format!("an opening without copper at {} {}, for paste or in the mask, is left out", mm(x), mm(y)));
            return Ok(());
        }
        if name.is_empty() {
            return Err(wrong(format!("the copper at {} {} has no name", mm(x), mm(y)))
                .help("give the pad a number in KiCad: here each belongs to a pin"));
        }
        // Copper with the number of another pad: on that pad it is a hole for heat, elsewhere a second foot of the same pin.
        if self.covered(name, x, y) {
            left.push(format!(
                "a further pad `{name}` at {} {} is left out: holes in a pad for heat are `vias` of `thermal`",
                mm(x),
                mm(y)
            ));
            return Ok(());
        }
        let mut own = name.to_string();
        let mut n = 1;
        while self.pads.iter().any(|q| q.name == own) {
            n += 1;
            own = format!("{name}_{n}");
        }
        let shape = match shape {
            "rect" | "roundrect" | "oval" | "circle" => shape,
            "trapezoid" | "custom" => {
                left.push(format!("pad `{name}` has a form of its own; it is a rectangle of {} x {} here", mm(w), mm(h)));
                "rect"
            }
            other => return Err(wrong(format!("pad `{name}` has the form `{other}` that KiCad does not have"))),
        };
        if drill.is_some() && p.one("drill").is_some_and(|d| d.one("offset").is_some()) {
            left.push(format!("pad `{name}` has its hole beside the middle; here it is in the middle"));
        }
        let mut line = format!("pad {} {} {shape} {} x {} {place}", quoted(&own), if hole.is_some() { "tht" } else { "smd" }, mm(w), mm(h));
        match hole {
            Some(hole) => line.push_str(&format!(" drill {hole}")),
            None if !on("F.Paste") => line.push_str(" no-paste"),
            None => {}
        }
        self.pads.push(Placed { name: own, number: name.to_string(), x, y, w, h });
        self.lines.push(line);
        Ok(())
    }
}

// ------------------------------------------------------------------ SPICE

/// 4.7k, 10MEG, 0.5pF: the unit behind the letter says nothing.
fn spice_number(word: &str) -> Option<f64> {
    let word = word.to_ascii_lowercase();
    let digits = word.char_indices().take_while(|&(i, c)| {
        c.is_ascii_digit()
            || c == '.'
            || matches!(c, '+' | '-') && (i == 0 || word[..i].ends_with('e'))
            || c == 'e' && word[i + 1..].starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-'))
    });
    let end = digits.last().map_or(0, |(i, _)| i + 1);
    let exponent = match &word[end..] {
        r if r.starts_with("meg") => 6,
        r => match r.chars().next() {
            Some('t') => 12,
            Some('g') => 9,
            Some('k') => 3,
            Some('m') => -3,
            Some('u' | 'µ') => -6,
            Some('n') => -9,
            Some('p') => -12,
            Some('f') => -15,
            _ => 0,
        },
    };
    // The exponent is moved in the text, for 4.7 times 1e-9 is not quite the number that 4.7e-9 is.
    let number: f64 = word[..end].parse().ok()?;
    format!("{number:e}").split_once('e').and_then(|(m, e)| format!("{m}e{}", e.parse::<i32>().ok()? + exponent).parse().ok())
}

/// The line of `model { }`.
fn model(text: &str, symbol: &mut Symbol, left: &mut Vec<String>) -> Said<String> {
    let mut lines: Vec<String> = Vec::new();
    for l in text.lines().map(|l| l.split([';', '$']).next().unwrap_or_default().trim()).filter(|l| !l.is_empty() && !l.starts_with('*')) {
        match (l.strip_prefix('+'), lines.last_mut()) {
            (Some(more), Some(last)) => *last = format!("{last} {more}"),
            _ => lines.push(l.to_string()),
        }
    }
    let starts = |l: &&String, word: &str| l.split_whitespace().next().is_some_and(|w| w.eq_ignore_ascii_case(word));
    if let Some(l) = lines.iter().find(|l| starts(l, ".subckt")) {
        let name = l.split_whitespace().nth(1).unwrap_or_default().to_string();
        return Err(wrong(format!("`{name}` is a circuit of its own, and only a `.model` can be taken over"))
            .help("fit the elements of docs/PACKAGES.md to the curves of the datasheet"));
    }
    let models: Vec<&String> = lines.iter().filter(|l| starts(l, ".model")).collect();
    let [line] = models.as_slice() else {
        return Err(wrong(format!("it has {} lines `.model`, and one is needed", models.len())));
    };
    let words = line.replace(['(', ')', ','], " ").replace('=', " = ");
    let words: Vec<&str> = words.split_whitespace().collect();
    let (name, ty) = (words.get(1).copied().unwrap_or_default(), words.get(2).map(|t| t.to_lowercase()).unwrap_or_default());
    // Ours, theirs, and the unit.
    type Known = &'static [(&'static str, &'static str, &'static str)];
    const DIODE: Known =
        &[("is", "is", "A"), ("n", "n", ""), ("rs", "rs", "ohm"), ("cj", "cjo", "F"), ("cj", "cj0", "F"), ("bv", "bv", "V")];
    const BIPOLAR: Known = &[
        ("is", "is", "A"),
        ("bf", "bf", ""),
        ("br", "br", ""),
        ("vaf", "vaf", "V"),
        ("vaf", "va", "V"),
        ("rb", "rb", "ohm"),
        ("cbe", "cje", "F"),
        ("cbc", "cjc", "F"),
    ];
    let (known, ends): (Known, &[&[&str]]) = match ty.as_str() {
        "d" => (DIODE, &[&["A", "ANODE"], &["K", "CATHODE", "C"]]),
        "npn" | "pnp" => (BIPOLAR, &[&["C", "COLLECTOR"], &["B", "BASE"], &["E", "EMITTER"]]),
        other => {
            let text = format!("`{name}` is a model of the kind `{other}`, and only `D`, `NPN` and `PNP` can be taken over");
            return Err(wrong(text).help("fit the elements of docs/PACKAGES.md to the curves of the datasheet"));
        }
    };
    // The model says what flows through them; as an `input` the base would want levels.
    for p in symbol.pins.iter_mut().filter(|p| ends.iter().any(|names| names.contains(&p.name.to_uppercase().as_str()))) {
        p.kind = "passive";
    }
    let mut element = if ty == "d" { "diode d".to_string() } else { format!("{ty} q") };
    for names in ends {
        let mut found = symbol.pins.iter().filter(|p| names.contains(&p.name.to_uppercase().as_str()));
        match (found.next(), found.next()) {
            (Some(p), None) => element.push_str(&format!(" {}", quoted(&p.name))),
            _ => return Err(wrong(format!("the symbol has not exactly one pin `{}`, which the model needs", names[0]))),
        }
    }
    let mut dropped = Vec::new();
    for at in 3..words.len() {
        if words[at] != "=" {
            continue;
        }
        let (key, value) = (words[at - 1].to_lowercase(), words.get(at + 1).copied().unwrap_or_default());
        match known.iter().find(|k| k.1 == key) {
            None => dropped.push(key.to_uppercase()),
            Some((ours, _, unit)) => {
                let v = spice_number(value).ok_or_else(|| wrong(format!("`{key}` of `{name}` is `{value}`, which is no number")))?;
                element.push_str(&format!(" {ours} {v:e}{unit}"));
            }
        }
    }
    if !element.contains(" is ") {
        return Err(wrong(format!("`{name}` does not say its IS")));
    }
    if !dropped.is_empty() {
        left.push(format!(
            "of the model {} are left out, for the elements here have nothing like them: hold it against the curves",
            dropped.join(", ")
        ));
    }
    Ok(element)
}

// ---------------------------------------------------------------- package

fn quoted(name: &str) -> String {
    let plain = (name.starts_with(|c: char| c.is_ascii_alphabetic()) || name.chars().all(|c| c.is_ascii_digit()))
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if plain { name.to_string() } else { text_of(name) }
}

fn text_of(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    format!("\"{}\"", s.replace('\\', "/").replace('"', "'"))
}

/// `bc847-c` to `Bc847C`.
fn type_name(name: &str) -> String {
    let words = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty());
    let all: String = words.map(|w| w[..1].to_uppercase() + &w[1..].to_lowercase()).collect();
    if all.starts_with(|c: char| c.is_ascii_alphabetic()) { all } else { format!("P{all}") }
}

fn write(symbol: &Symbol, land: &Land, model: Option<&str>, left: &mut Vec<String>) -> String {
    let about = |names: &[&str]| names.iter().find_map(|n| symbol.about.get(*n)).map(String::as_str).filter(|v| !v.is_empty() && *v != "~");
    let brief = about(&["Description", "ki_description"]).unwrap_or(&symbol.name);
    let class = match about(&["Reference"]).unwrap_or_default().trim_end_matches(|c: char| !c.is_ascii_alphabetic()) {
        "R" => "resistor",
        "C" => "capacitor",
        "L" => "inductor",
        "F" => "fuse",
        "D" => "diode",
        "Q" => "transistor",
        "J" | "P" => "connector",
        "SW" => "switch",
        "K" => "relay",
        "Y" => "crystal",
        _ => "other",
    };
    let supplies: Vec<&Pin> = symbol.pins.iter().filter(|p| p.kind == "power-in").collect();
    let mut s = format!(
        "package \"0.1.0\"\nbrief {brief}\n\n\
         // Begun with `nihilo import` from the symbol {} and the footprint {}. Nothing here has been held against a\n\
         // datasheet yet: neither the pads nor what is missing, limits, levels and ratings.\n\
         part {} {{\n    class {class}\n    brief {brief}\n",
        text_of(&symbol.name),
        text_of(&land.name),
        type_name(&symbol.name),
        brief = text_of(brief),
    );
    for p in &symbol.pins {
        let feet = |n: &String| land.pads.iter().filter(|q| q.number == *n).map(|q| quoted(&q.name)).collect::<Vec<_>>();
        let pads: Vec<String> = p.pads.iter().flat_map(|n| if feet(n).is_empty() { vec![quoted(n)] } else { feet(n) }).collect();
        let _ = write!(s, "    pin {} {} {}", pads.join(" "), quoted(&p.name), p.kind);
        if let ("input" | "output" | "bidir" | "open-drain", [one]) = (p.kind, supplies.as_slice()) {
            let _ = write!(s, " supply {}", quoted(&one.name));
        }
        s.push('\n');
        for pad in p.pads.iter().filter(|n| !land.pads.iter().any(|q| q.number == **n)) {
            left.push(format!("the pin {} has the pad `{pad}`, which the footprint does not have", p.name));
        }
    }
    for pad in land.pads.iter().filter(|q| !symbol.pins.iter().any(|p| p.pads.contains(&q.number))).map(|q| &q.name) {
        left.push(format!("the footprint has a pad `{pad}`, which no pin of the symbol has"));
    }
    if let Some(m) = model {
        let _ = writeln!(s, "    model {{ {m} }}");
    }
    let mut source = format!("mpn {}", text_of(about(&["MPN", "Manufacturer_Part_Number", "Value"]).unwrap_or(&symbol.name)));
    if let Some(sheet) = about(&["Datasheet"]).filter(|d| d.starts_with("http")) {
        let _ = write!(source, "; datasheet {}", text_of(sheet));
    }
    let _ = writeln!(s, "    source {{ {source} }}");
    let _ = writeln!(s, "    footprint {} {{", text_of(&land.name));
    for l in &land.lines {
        let _ = writeln!(s, "        {l}");
    }
    s.push_str("    }\n}\n");
    s
}
