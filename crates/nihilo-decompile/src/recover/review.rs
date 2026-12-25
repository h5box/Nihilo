//! What the compiler makes of the source, compared with the board.

use crate::parts::some;
use crate::source::Sheet;
use nihilo_geom::place;
use nihilo_ir::{Design, Diag, Diags, Layout, Severity};
use nihilo_lang::{Project, compile};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Review {
    /// Parts for which it took another product than the list.
    pub others: BTreeSet<usize>,
    /// The first error.
    pub error: Option<String>,
    /// Parts of a value and size of which the catalog has nothing that bears what is on the board.
    pub weak: Vec<usize>,
    added: Vec<String>,
    pub difference: Option<String>,
    /// Parts whose old place misses a wish, and by how many mm.
    unwanted: Vec<(String, f64)>,
}

impl Review {
    pub fn of(project: &Project, sheet: &Sheet) -> Review {
        let compiled = compile(project);
        let error = compiled.diags.0.iter().find(|d| d.severity == Severity::Error);
        let mut review = Review { error: error.map(|d| format!("{} {}", d.code, d.message)), ..Default::default() };
        let weak = |name: &String| compiled.diags.0.iter().any(|d| d.code == "E032" && d.subject.contains(name));
        review.weak = (0..sheet.names.parts.len()).filter(|p| weak(&sheet.names.parts[*p])).collect();
        let Some(design) = compiled.design else { return review };
        for (p, name) in sheet.names.parts.iter().enumerate() {
            let part = &sheet.found.parts[p];
            let row = part.rows.first().map(|r| &sheet.library.types[part.ty].rows[*r]).filter(|_| part.certain);
            let (Some(row), Some(id)) = (row, design.part_by_path(name)) else { continue };
            let s = &design.parts[id].source;
            let same = if row.get("lcsc").is_empty() { s.mpn == row.get("mpn") } else { s.lcsc.as_deref() == Some(row.get("lcsc")) };
            if !same {
                review.others.insert(p);
            }
        }
        review.added = design.parts.iter().filter(|p| p.inferred.is_some()).map(|p| p.path.clone()).collect();
        let placements = design.real_parts().filter_map(|(p, _)| place::fixed(&design, p)).collect();
        for (part, _, by) in place::misses(&design, &Layout { placements, ..Layout::default() }) {
            let path = &design.parts[part].path;
            match review.unwanted.iter_mut().find(|(p, _)| p == path) {
                Some((_, most)) => *most = most.max(by),
                None => review.unwanted.push((path.clone(), by)),
            }
        }
        review.difference = difference(&design, sheet);
        review
    }

    pub fn tell(&self, sheet: &Sheet, notes: &mut Diags) {
        if let Some(error) = &self.error {
            let text = format!("the source does not compile as it stands: {error}");
            notes.push(Diag::warning("D018", text).help("the board has something the language cannot say; correct the source by hand"));
        }
        if !self.added.is_empty() {
            let text = format!("compiling adds {}: a datasheet asks for it, and the board has nothing that serves", some(&self.added));
            notes.push(
                Diag::warning("D017", text).help("`nihilo check` gives the reason for each; a board like the old one would do without"),
            );
        }
        if !self.unwanted.is_empty() {
            let each: Vec<String> = self.unwanted.iter().map(|(path, by)| format!("{path} (by {by:.1} mm)")).collect();
            let text = format!("these parts miss the place that a data sheet or a package wants for them: {}", some(&each));
            let help = "`nihilo fab` refuses these places: remove their lines from `board`, and the compiler looks for others";
            notes.push(self.unwanted.iter().fold(Diag::warning("D023", text).help(help), |d, (path, _)| d.about(path.clone())));
        }
        if let Some(what) = &self.difference {
            notes.push(Diag::warning("D018", format!("the source does not say the same as the board: {what}")));
        }
        let others: Vec<&str> = self.others.iter().map(|p| sheet.names.parts[*p].as_str()).collect();
        if !others.is_empty() {
            let text = format!("the compiler takes other products than the list for {}", some(&others));
            notes.push(Diag::warning("D018", text).help("compare the numbers in the new parts list with the old one"));
        }
    }
}

/// The first wire that the source has and the board has not, or the other way
/// round.
fn difference(design: &Design, sheet: &Sheet) -> Option<String> {
    let mut of_net: BTreeMap<usize, usize> = BTreeMap::new();
    for (p, name) in sheet.names.parts.iter().enumerate() {
        let Some(id) = design.part_by_path(name) else { return Some(format!("{name} is missing")) };
        for (pin, net) in sheet.wiring.of[p].iter().enumerate() {
            let theirs = design.parts[id].pins.get(pin).copied().flatten();
            let pin_name = &sheet.library.types[sheet.found.parts[p].ty].def.pins[pin].name;
            match (net, theirs) {
                (None, _) => {}
                (Some(_), None) => return Some(format!("{name}.{pin_name} is not connected")),
                (Some(ours), Some(theirs)) => {
                    if *of_net.entry(theirs).or_insert(*ours) != *ours {
                        return Some(format!("{name}.{pin_name} is on the net {}", design.nets[theirs].name));
                    }
                }
            }
        }
    }
    let mut seen: BTreeMap<usize, usize> = BTreeMap::new();
    for (theirs, ours) in of_net {
        if let Some(other) = seen.insert(ours, theirs) {
            return Some(format!("{} and {} are one net on the board", design.nets[other].name, design.nets[theirs].name));
        }
    }
    None
}
