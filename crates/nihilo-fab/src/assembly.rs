//! What the assembler fits, and the two lists that tell it so.

use crate::gerber::number;
use nihilo_ir::*;

/// As many designators as the assembler reads from one row.
const MOST_IN_A_ROW: usize = 200;

/// A part that the assembler fits.
#[derive(Clone, Copy)]
pub struct Placed<'a> {
    pub id: PartId,
    pub part: &'a Part,
    pub at: &'a Placement,
    /// Its number in the catalogue the assembler takes parts from.
    pub number: &'a str,
    pub frame: &'a CplFrame,
}

impl Placed<'_> {
    /// Position and angle as the placement list has them.
    pub fn listed(&self) -> (f64, f64, f64) {
        // Adding zero turns -0 into 0.
        let round = |v: f64, digits: f64| (v * digits).round() / digits + 0.0;
        let (x, y, rot) = self.at.cpl(self.frame);
        (round(x, 1e4), round(y, 1e4), round(rot, 1e3).rem_euclid(360.0))
    }
}

/// What the assembler fits, by designator. The rest is left to whoever orders: parts
/// meant to be fitted by hand, and those of which the assembler would not know which
/// one it is or how it lies.
pub fn placed<'a>(d: &'a Design, l: &'a Layout) -> Vec<Placed<'a>> {
    let by_machine = d.real_parts().filter(|(id, p)| !p.source.by_hand && d.def(*id).class != PartClass::TestPoint);
    let one = |(id, part): (PartId, &'a Part)| {
        let s = &part.source;
        Some(Placed { id, part, at: l.placement(id)?, number: s.lcsc.as_deref()?, frame: s.cpl.as_ref()? })
    };
    let mut out: Vec<Placed> = by_machine.filter_map(one).collect();
    out.sort_by_key(|p| natural(&p.part.refdes));
    out
}

/// Everything with the same number.
pub struct Kind<'a> {
    pub number: &'a str,
    pub comment: String,
    pub footprint: String,
    pub parts: Vec<Placed<'a>>,
}

pub fn kinds<'a>(d: &'a Design, placed: &[Placed<'a>]) -> Vec<Kind<'a>> {
    let mut out: Vec<Kind> = Vec::new();
    for p in placed {
        match out.iter_mut().find(|k| k.number == p.number) {
            Some(kind) => kind.parts.push(*p),
            None => {
                let (comment, footprint) = (comment(p.part, d.def(p.id)), package(d, p.id));
                out.push(Kind { number: p.number, comment, footprint, parts: vec![*p] });
            }
        }
    }
    out
}

pub fn designators(parts: &[Placed], between: &str) -> String {
    parts.iter().map(|p| p.part.refdes.as_str()).collect::<Vec<_>>().join(between)
}

/// `<name>-bom.csv`
pub fn bill(d: &Design, placed: &[Placed]) -> String {
    let mut out = row(["Comment", "Designator", "Footprint", "JLCPCB Part #"]);
    for kind in kinds(d, placed) {
        for parts in kind.parts.chunks(MOST_IN_A_ROW) {
            out += &row([&kind.comment, &designators(parts, ","), &kind.footprint, kind.number]);
        }
    }
    out
}

/// `<name>-cpl.csv`
pub fn positions(placed: &[Placed]) -> String {
    let mut out = row(["Designator", "Mid X", "Mid Y", "Layer", "Rotation"]);
    for p in placed {
        let (x, y, rot) = p.listed();
        let layer = if p.at.layer == Layer::Top { "T" } else { "B" };
        out += &row([&p.part.refdes, &format!("{x:.4}"), &format!("{y:.4}"), layer, &number(rot)]);
    }
    out
}

/// What a part is, in a word: its value, or else the maker's number.
pub fn comment(part: &Part, def: &PartDef) -> String {
    match &part.value {
        Some(v) => value(v),
        None if !part.source.mpn.is_empty() => part.source.mpn.clone(),
        None => def.name.clone(),
    }
}

/// A value in letters that every program can read: `470R`, `1k`, `100nF`.
pub fn value(v: &Quantity) -> String {
    let text = v.to_string();
    match text.strip_suffix('Ω') {
        Some(ohms) if ohms.ends_with(['k', 'M', 'G']) => ohms.into(),
        Some(ohms) => format!("{ohms}R"),
        None => text,
    }
}

/// The name of the land pattern. Those of chips are sizes; with a letter in front, a
/// resistor and a capacitor of the same size are told apart.
fn package(d: &Design, id: PartId) -> String {
    let name = &d.footprint(id).name;
    match name.starts_with(|c: char| c.is_ascii_digit()) {
        true => format!("{}{name}", d.def(id).class.prefix()),
        false => name.clone(),
    }
}

/// One line of a CSV file after RFC 4180, the end of the line included.
pub fn row<const N: usize>(cells: [&str; N]) -> String {
    let quoted = cells.map(|c| {
        // A line break inside a cell is legal, but not every program knows it.
        let line = c.split(char::is_control).collect::<Vec<_>>().join(" ");
        if line.contains([',', ';', '"']) || line.trim() != line { format!("\"{}\"", line.replace('"', "\"\"")) } else { line }
    });
    quoted.join(",") + "\r\n"
}
