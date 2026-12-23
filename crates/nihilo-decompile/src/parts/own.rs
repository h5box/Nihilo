//! Types for parts that the registry does not know: their pads as the board has
//! them.

use crate::excellon::Hole;
use crate::geometry::distance;
use crate::lands::Land;
use crate::library::{Library, Own, Row, Type};
use crate::search::turn;
use crate::tables::Listed;
use crate::values;
use nihilo_geom::{Point, Rect};
use nihilo_ir::{Body, Footprint, Layer, Pad, PadKind, PartClass, PartDef, PinDef, PinKind, Ratings, RectMm, Sourcing, sin_cos_deg};
use std::collections::BTreeMap;

/// Where a part of a new type stands. The type is drawn as seen from there.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub at: Point,
    pub rot: f64,
    pub layer: Layer,
}

impl Frame {
    /// The inverse of [`crate::search::placed`].
    fn local(&self, p: Point) -> Point {
        let (s, c) = sin_cos_deg(self.rot);
        let d = (p.0 - self.at.0, p.1 - self.at.1);
        let (x, y) = (c * d.0 + s * d.1, c * d.1 - s * d.0);
        (if self.layer == Layer::Bottom { -x } else { x }, y)
    }
}

/// A frame for pads: the angle of the list if the pads lie along it, else theirs.
pub fn frame(lands: &[&Land], at: Option<Point>, rot: Option<f64>) -> Frame {
    let layer = lands.iter().find(|l| l.hole.is_none()).map_or(Layer::Top, |l| l.layer);
    let own = direction(lands);
    let rot = match rot {
        Some(rot) if (turn(own, rot) + 45.0).rem_euclid(90.0) - 45.0 < 0.6 && (turn(own, rot) + 45.0).rem_euclid(90.0) - 45.0 > -0.6 => rot,
        _ => own,
    };
    let bounds = Rect::around(lands.iter().flat_map(|l| l.ring.iter().copied())).unwrap_or(Rect { min: (0.0, 0.0), max: (0.0, 0.0) });
    let at = at.unwrap_or(((bounds.min.0 + bounds.max.0) / 2.0, (bounds.min.1 + bounds.max.1) / 2.0));
    Frame { at, rot: rot.rem_euclid(360.0), layer }
}

/// The angle that most pads lie along, -45..45 degrees.
fn direction(lands: &[&Land]) -> f64 {
    let quarter = |a: f64| a - 90.0 * (a / 90.0).round();
    let mut angles: Vec<f64> = lands
        .iter()
        .filter(|l| (l.form.w - l.form.h).abs() > 0.05 || l.form.shape == nihilo_ir::PadShape::Rect)
        .map(|l| l.form.rot)
        .collect();
    if angles.is_empty() {
        // Round pads: along the shortest line between two.
        let pairs = lands.iter().enumerate().flat_map(|(i, a)| lands[..i].iter().map(move |b| (a.at, b.at)));
        let nearest = pairs.min_by(|a, b| distance(a.0, a.1).total_cmp(&distance(b.0, b.1)));
        return nearest.map_or(0.0, |(a, b)| tidy(quarter((b.1 - a.1).atan2(b.0 - a.0).to_degrees())));
    }
    angles.sort_by(f64::total_cmp);
    let votes = |a: f64| angles.iter().filter(|b| quarter(a - **b).abs() < 0.5).count();
    tidy(angles.iter().copied().max_by_key(|a| (votes(*a), (-a.abs() * 100.0) as i64)).unwrap_or(0.0))
}

fn tidy(rot: f64) -> f64 {
    let whole = rot.round();
    if (whole - rot).abs() < 0.2 { whole } else { (rot * 100.0).round() / 100.0 }
}

pub struct Drawing {
    pub footprint: Footprint,
    /// The files do not number the pads.
    pub counted: bool,
    /// Pads whose shape the language cannot draw.
    pub approximate: Vec<String>,
    /// Name of each number that the files give.
    pub names: BTreeMap<String, String>,
}

/// The pattern that pads and unplated holes form, seen from a frame.
pub fn draw(name: &str, lands: &[&Land], bare: &[&Hole], holes: &[Hole], frame: &Frame) -> Drawing {
    let micron = |v: f64| (v * 1000.0).round() / 1000.0 + 0.0;
    let mut approximate = Vec::new();
    let mut names = BTreeMap::new();
    let points: Vec<Point> = lands.iter().map(|l| frame.local(l.at)).collect();
    let told = lands.iter().all(|l| l.label.pin.as_ref().is_some_and(|(n, _)| !n.is_empty()));
    let numbers =
        if told { lands.iter().map(|l| number(&l.label.pin.as_ref().expect("told").0)).collect() } else { counted(lands, &points) };
    let mut pads = Vec::new();
    for ((l, p), num) in lands.iter().zip(&points).zip(&numbers) {
        // Pads lie along the frame or across it.
        let off = (l.form.rot - frame.rot).rem_euclid(180.0);
        let across = (off - 90.0).abs() < 45.0;
        let askew = l.form.shape != nihilo_ir::PadShape::Circle && ((off + 45.0).rem_euclid(90.0) - 45.0).abs() > 0.6;
        if l.form.error > 0.05 || askew {
            approximate.push(num.clone());
        }
        let (w, h) = if across { (l.form.h, l.form.w) } else { (l.form.w, l.form.h) };
        let drill = l.hole.map(|h| slot(&holes[h], frame));
        if let Some((_, Some(name))) = &l.label.pin {
            names.entry(num.clone()).or_insert_with(|| name.clone());
        }
        pads.push(Pad {
            num: num.clone(),
            kind: if drill.is_some() { PadKind::Tht } else { PadKind::Smd },
            shape: l.form.shape,
            x: micron(p.0),
            y: micron(p.1),
            w: micron(w),
            h: micron(h),
            drill,
            paste: l.paste,
        });
    }
    for h in bare {
        let p = frame.local(crate::search::middle(h));
        let size = slot(h, frame);
        pads.push(Pad {
            num: String::new(),
            kind: PadKind::Npth,
            shape: nihilo_ir::PadShape::Oval,
            x: micron(p.0),
            y: micron(p.1),
            w: size.0,
            h: size.1,
            drill: Some(size),
            paste: false,
        });
    }
    let order = |p: &Pad| (p.num.is_empty(), p.num.parse::<u32>().unwrap_or(u32::MAX), p.num.clone());
    pads.sort_by_key(order);
    let r = Rect::around(pads.iter().flat_map(|p| [(p.x - p.w / 2.0, p.y - p.h / 2.0), (p.x + p.w / 2.0, p.y + p.h / 2.0)]))
        .unwrap_or(Rect { min: (0.0, 0.0), max: (0.0, 0.0) })
        .grown(0.25);
    let courtyard = RectMm { x0: micron(r.min.0), y0: micron(r.min.1), x1: micron(r.max.0), y1: micron(r.max.1) };
    let footprint = Footprint { name: name.to_string(), pads, courtyard, ..Default::default() };
    Drawing { footprint, counted: !told, approximate, names }
}

/// A drill as the frame sees it: round, or a slot along or across.
fn slot(h: &Hole, frame: &Frame) -> (f64, f64) {
    let micron = |v: f64| (v * 1000.0).round() / 1000.0;
    let (a, b) = (frame.local(h.from), frame.local(h.to));
    let (dx, dy) = ((a.0 - b.0).abs(), (a.1 - b.1).abs());
    let (d, long) = (micron(h.diameter), micron(h.diameter + distance(a, b)));
    if dx > dy { (long, d) } else { (d, long) }
}

/// Pad numbers may hold characters that the language does not take.
fn number(text: &str) -> String {
    let clean: String = text.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if clean.is_empty() { "M".into() } else { clean }
}

/// Counts pads as makers do: down the left side, up the right one, or along the row.
fn counted(lands: &[&Land], points: &[Point]) -> Vec<String> {
    let n = points.len();
    let lines = |of: fn(&Point) -> f64| {
        let mut v: Vec<f64> = points.iter().map(of).collect();
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 0.1);
        v
    };
    let (columns, rows) = (lines(|p| p.0), lines(|p| p.1));
    let mut order: Vec<usize> = (0..n).collect();
    let middle = ((columns[0] + columns[columns.len() - 1]) / 2.0, (rows[0] + rows[rows.len() - 1]) / 2.0);
    let by = |order: &mut Vec<usize>, key: &dyn Fn(Point) -> (f64, f64)| {
        order.sort_by(|a, b| {
            let (a, b) = (key(points[*a]), key(points[*b]));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
    };
    if rows.len() == 1 {
        by(&mut order, &|p| (p.0, 0.0));
    } else if columns.len() == 1 {
        by(&mut order, &|p| (-p.1, 0.0));
    } else if columns.len() == 2 {
        by(&mut order, &|p| if p.0 < middle.0 { (0.0, -p.1) } else { (1.0, p.1) });
    } else if rows.len() == 2 {
        by(&mut order, &|p| if p.1 < middle.1 { (0.0, p.0) } else { (1.0, -p.0) });
    } else {
        // Around the edge from the upper left corner, then what is inside.
        let half = ((columns[columns.len() - 1] - columns[0]) / 2.0, (rows[rows.len() - 1] - rows[0]) / 2.0);
        by(&mut order, &|p| {
            let (x, y) = ((p.0 - middle.0) / half.0, (p.1 - middle.1) / half.1);
            let edge = if x.abs().max(y.abs()) > 0.6 { 0.0 } else { 1.0 };
            (edge, (y.atan2(x).to_degrees() - 135.0).rem_euclid(360.0))
        });
    }
    // One pad of another shape marks the beginning of a row.
    let odd = |i: &usize| lands.iter().filter(|l| l.form.shape == lands[*i].form.shape).count() == 1;
    if n > 2 && odd(&order[n - 1]) && !odd(&order[0]) && (rows.len() == 1 || columns.len() == 1) {
        order.reverse();
    }
    let mut out = vec![String::new(); n];
    for (k, i) in order.into_iter().enumerate() {
        out[i] = (k + 1).to_string();
    }
    out
}

/// The class that a designator stands for.
pub fn class(designator: &str) -> PartClass {
    let letters: String = designator.chars().take_while(char::is_ascii_alphabetic).collect::<String>().to_ascii_uppercase();
    match letters.as_str() {
        "R" | "RN" | "RV" | "VR" | "RP" => PartClass::Resistor,
        "C" | "CP" | "EC" => PartClass::Capacitor,
        "L" | "FB" => PartClass::Inductor,
        "D" | "Z" | "ZD" | "TVS" | "CR" => PartClass::Diode,
        "LED" => PartClass::Led,
        "Q" | "T" | "VT" => PartClass::Transistor,
        "J" | "P" | "CN" | "X" | "CON" | "USB" | "JP" | "H" | "XS" | "XP" => PartClass::Connector,
        "SW" | "S" | "BTN" | "KEY" | "K" => PartClass::Switch,
        "BZ" | "LS" | "SP" => PartClass::Sounder,
        "TP" => PartClass::TestPoint,
        _ => PartClass::Other,
    }
}

/// What a line of the list says about the electrical side of a type.
pub fn row(l: &Listed, class: PartClass) -> Row {
    let mut cells = BTreeMap::new();
    let mut set = |k: &str, v: String| {
        if !v.is_empty() {
            cells.insert(k.to_string(), v);
        }
    };
    if let Some(r) = values::of_class(&l.value, class) {
        set("value", r.value.map_or(String::new(), |v| values::written(v, class)));
        set("volts", r.volts.map_or(String::new(), |v| format!("{v}V")));
        set("tolerance", r.tolerance.map_or(String::new(), |v| format!("{}%", v * 100.0)));
    }
    set("mpn", l.mpn.clone());
    set("maker", l.maker.clone());
    set("lcsc", l.lcsc.clone());
    Row { cells }
}

/// A type of the project's own around a drawing.
pub fn new(library: &Library, drawing: Drawing, l: &Listed, class: PartClass, fitted: bool, series: bool) -> Type {
    let name = type_name(library, l, class, fitted, series, &drawing.footprint);
    let mut pins: Vec<PinDef> = Vec::new();
    for p in drawing.footprint.pads.iter().filter(|p| p.kind != PadKind::Npth) {
        if pins.iter().any(|pin| pin.pads[0] == p.num) {
            continue;
        }
        let wanted = drawing.names.get(&p.num).map(|n| pin_name(n)).filter(|n| !n.is_empty() && !pins.iter().any(|p| p.name == *n));
        let name = wanted.unwrap_or_else(|| format!("P{}", p.num));
        pins.push(pin(name, p.num.clone()));
    }
    let two = pins.len() == 2 && drawing.footprint.pads.iter().filter(|p| p.kind != PadKind::Npth).count() == 2;
    let plated = drawing.footprint.pads.iter().any(|p| p.kind == PadKind::Tht);
    let r = drawing.footprint.courtyard;
    let size = ((r.x1 - r.x0 - 0.5).max(0.4), (r.y1 - r.y0 - 0.5).max(0.4), 1.0);
    let middle = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0, 0.0);
    let body = Body { size_mm: size, offset_mm: middle, leads_mm: if plated { 1.0 } else { 0.0 }, ..Default::default() };
    let path = name.to_ascii_lowercase();
    let def = PartDef {
        brief: String::new(),
        package: path.clone(),
        version: "1.0.0".into(),
        class,
        ports: Vec::new(),
        functions: Vec::new(),
        footprints: vec![drawing.footprint],
        body,
        ratings: Ratings::default(),
        needs: Vec::new(),
        stimuli: Vec::new(),
        behavior: None,
        through: two.then_some((0, 1)),
        drivers: Vec::new(),
        accessories: Vec::new(),
        span: None,
        pins,
        name,
    };
    let own = Own { path, counted: drawing.counted, approximate: drawing.approximate, listed: l.clone(), fitted, series };
    Type {
        def,
        source: Sourcing::default(),
        rows: Vec::new(),
        params: series.then(|| parameter(class)).into_iter().collect(),
        own: Some(own),
    }
}

fn parameter(class: PartClass) -> crate::library::ParamInfo {
    let kind = match class {
        PartClass::Resistor => "resistance",
        PartClass::Capacitor => "capacitance",
        _ => "inductance",
    };
    crate::library::ParamInfo { name: "value".into(), kind: kind.into(), default: None, at_least: false }
}

fn pin(name: String, pad: String) -> PinDef {
    PinDef {
        name,
        pads: vec![pad],
        kind: PinKind::Passive,
        supply: None,
        operating: None,
        absolute: None,
        absolute_over_supply: None,
        vih: None,
        vil: None,
        drive_ohms: None,
        pull_ohms: None,
        max_amps: None,
        leakage_amps: None,
        clamp_max_amps: None,
        farads: None,
        required: false,
    }
}

/// `PB0/MOSI` as `PB0_MOSI`, `~{RESET}` as `nRESET`
pub fn pin_name(text: &str) -> String {
    let text = text.replace("~{", "n").replace('~', "n").replace('+', "P").replace('}', "");
    let mut out = String::new();
    for c in text.trim().chars() {
        let c = if c.is_ascii_alphanumeric() { c } else { '_' };
        if !(c == '_' && out.ends_with('_')) {
            out.push(c);
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.starts_with(|c: char| c.is_ascii_digit()) { format!("P{out}") } else { out }
}

/// `LM358N` as `Lm358n`, a series of resistors by its footprint.
fn type_name(library: &Library, l: &Listed, class: PartClass, fitted: bool, series: bool, f: &Footprint) -> String {
    let kind = match class {
        PartClass::Resistor => "Res",
        PartClass::Capacitor => "Cap",
        PartClass::Inductor => "Coil",
        PartClass::Diode => "Diode",
        PartClass::Led => "Led",
        PartClass::Transistor => "Transistor",
        PartClass::Connector => "Connector",
        PartClass::Switch => "Switch",
        PartClass::Sounder => "Sounder",
        PartClass::TestPoint => "Pad",
        _ => "Part",
    };
    let first = |texts: &[&str]| texts.iter().map(|t| words(t)).find(|w| !w.is_empty()).unwrap_or_default();
    let base = if !fitted {
        format!("NotFitted{}", first(&[&l.footprint]))
    } else if series {
        let size = l.footprint.split(['_', ' ']).filter(|w| w.len() > 1).take(3).collect::<Vec<_>>().join(" ");
        format!("{kind}{}", first(&[&size, &f.name]))
    } else {
        first(&[&l.mpn, &l.value, &l.lcsc])
    };
    let base = match base.chars().next() {
        None => format!("{kind}{}", f.pads.iter().filter(|p| p.kind != PadKind::Npth).count()),
        Some(c) if c.is_ascii_digit() => format!("{kind}{base}"),
        Some(_) => base,
    };
    let taken = |n: &str| {
        library.types.iter().any(|t| t.def.name.eq_ignore_ascii_case(n)) || library.reserved.iter().any(|r| r.eq_ignore_ascii_case(n))
    };
    let mut name = base.clone();
    for k in 2.. {
        if !taken(&name) {
            break;
        }
        name = format!("{base}V{k}");
    }
    name
}

/// Letters and digits of a text as one word that starts with a capital.
fn words(text: &str) -> String {
    let mut out = String::new();
    for w in text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()) {
        if out.len() + w.len() > 24 && !out.is_empty() {
            break;
        }
        let mut c = w.chars();
        out.extend(c.next().map(|c| c.to_ascii_uppercase()));
        out.extend(c.map(|c| c.to_ascii_lowercase()));
    }
    out.truncate(32);
    out
}
