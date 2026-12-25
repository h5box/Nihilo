//! What the registry knows, arranged by what a finished board shows: land patterns
//! and order numbers.

use crate::parts::own::Numbers;
use crate::tables::Listed;
use crate::values;
use nihilo_ir::{Diags, Footprint, PartClass, PartDef, Sourcing};
pub use nihilo_lang::ParamInfo;
use nihilo_lang::parser::{Arg, StmtKind, parse};
use nihilo_lang::{ModuleInfo, PartInfo, Project, describe};
use std::collections::{BTreeMap, BTreeSet};

pub struct Library {
    pub types: Vec<Type>,
    pub modules: Vec<Module>,
    /// Names of parts that no board carries.
    pub reserved: Vec<String>,
    /// Designators of parts that are none of the catalog, whatever their value says.
    pub others: BTreeSet<String>,
}

pub struct Module {
    pub package: String,
    pub info: ModuleInfo,
}

/// A part of the registry, or a series of them.
pub struct Type {
    pub def: PartDef,
    pub source: Sourcing,
    pub rows: Vec<Row>,
    pub params: Vec<ParamInfo>,
    /// Set for types that this board adds.
    pub own: Option<Own>,
}

/// A type that the registry does not have.
#[derive(Clone, Debug, Default)]
pub struct Own {
    /// Directory below `packages/`.
    pub path: String,
    pub numbers: Numbers,
    /// Pads whose shape the language cannot draw.
    pub approximate: Vec<String>,
    /// What the lists say about the first part of this type.
    pub listed: Listed,
    pub fitted: bool,
    /// One type for all values.
    pub series: bool,
    /// Something speaks against the pads being all its own, and all there are.
    pub doubtful: bool,
}

/// A line of a catalog.
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub cells: BTreeMap<String, String>,
}

impl Row {
    pub fn get(&self, column: &str) -> &str {
        self.cells.get(column).map_or("", String::as_str)
    }
}

/// A type that a list may mean.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub ty: usize,
    pub row: Option<usize>,
    /// By a number that means this part and no other.
    pub certain: bool,
}

impl Type {
    pub fn footprint(&self, i: usize) -> &Footprint {
        &self.def.footprints[i]
    }

    /// Footprints that a row of the catalog, or the part without one, comes in.
    pub fn footprints(&self, row: Option<usize>) -> Vec<usize> {
        let named = row.map_or("", |r| self.rows[r].get("footprint"));
        match self.def.footprints.iter().position(|f| f.name == named) {
            Some(i) => vec![i],
            None => (0..self.def.footprints.len()).collect(),
        }
    }
}

impl Type {
    /// Arguments that make the compiler pick one of `wanted`: as few as possible.
    pub fn arguments(&self, wanted: &[usize]) -> Vec<(String, String)> {
        let Some(first) = wanted.first() else { return Vec::new() };
        let row = &self.rows[*first];
        let is_text = |c: &str| matches!(c, "footprint" | "mpn" | "lcsc" | "maker");
        let given = |c: &str| {
            let v = row.get(c);
            (!v.is_empty()).then(|| (c.to_string(), if is_text(c) { format!("\"{v}\"") } else { v.to_string() }))
        };
        let own: Vec<&str> = self.params.iter().map(|p| p.name.as_str()).collect();
        let (main, others) = own.split_first().map_or((None, &[][..]), |(m, o)| (Some(*m), o));
        let mut tries: Vec<Vec<&str>> = vec![vec![]];
        tries.extend(others.iter().map(|o| vec![*o]));
        tries.push(vec!["footprint"]);
        tries.extend(others.iter().map(|o| vec![*o, "footprint"]));
        tries.push(vec!["lcsc"]);
        tries.push(vec!["mpn"]);
        for extra in tries {
            let args: Vec<(String, String)> = main.iter().chain(&extra).filter_map(|c| given(c)).collect();
            let complete = args.len() == extra.len() + usize::from(main.is_some());
            if complete && self.picked(&args).is_some_and(|r| wanted.contains(&r)) {
                return args;
            }
        }
        main.iter().chain(&own[own.len().min(1)..]).chain(&["mpn", "lcsc"]).filter_map(|c| given(c)).collect()
    }

    /// The row that the compiler takes for arguments: recommended by its maker,
    /// on the assembly line, cheap - in this order.
    fn picked(&self, args: &[(String, String)]) -> Option<usize> {
        let number = |t: &str| nihilo_ir::Quantity::parse(t).ok().map(|q| q.value);
        let fits = |r: &Row| {
            let defaults = self.params.iter().filter_map(|p| Some((p.name.clone(), p.default.clone()?)));
            let open = defaults.filter(|(n, _)| !args.iter().any(|(a, _)| a == n));
            args.iter().cloned().chain(open).all(|(name, wanted)| {
                if !r.cells.contains_key(&name) {
                    return !self.rows.iter().any(|r| r.cells.contains_key(&name));
                }
                let (have, wanted) = (r.get(&name), wanted.trim_matches('"').to_string());
                match (number(have), number(&wanted)) {
                    (Some(h), Some(w)) if self.params.iter().any(|p| p.name == name && p.at_least) => h >= w * (1.0 - 1e-9),
                    (Some(h), Some(w)) => values::equal(h, w),
                    _ => have == wanted,
                }
            })
        };
        let price = |r: &Row| {
            let first = r.get("usd").split_whitespace().next().unwrap_or("");
            first.rsplit(':').next().and_then(|p| p.parse::<f64>().ok()).unwrap_or(f64::MAX)
        };
        let class = |r: &Row| (!matches!(r.get("lifecycle"), "" | "active"), !matches!(r.get("basic"), "1" | "true" | "yes"));
        let rows = self.rows.iter().enumerate().filter(|(_, r)| fits(r));
        rows.min_by(|a, b| class(a.1).cmp(&class(b.1)).then(price(a.1).total_cmp(&price(b.1)))).map(|(i, _)| i)
    }
}

impl Library {
    pub fn new(project: &Project, notes: &mut Diags) -> Library {
        let (mut types, mut modules, mut reserved) = (Vec::new(), Vec::new(), Vec::new());
        for path in project.registry.paths() {
            let info = match describe(project, path) {
                Ok(info) => info,
                Err(e) => {
                    notes.extend(e);
                    continue;
                }
            };
            modules.extend(info.modules.into_iter().map(|info| Module { package: path.to_string(), info }));
            let text = project.registry.get(path).and_then(|p| p.text("package.nhl")).unwrap_or_default();
            let catalogs = catalogs(text);
            for PartInfo { def, params, source, .. } in info.parts {
                if def.is_virtual() || def.footprints.is_empty() {
                    reserved.push(def.name);
                    continue;
                }
                let file = catalogs.get(&def.name).and_then(|f| project.registry.get(path)?.text(f));
                types.push(Type { def, source, rows: file.map(rows).unwrap_or_default(), params, own: None });
            }
        }
        Library { types, modules, reserved, others: BTreeSet::new() }
    }

    /// Whether a type of this name exists.
    pub fn is_taken(&self, name: &str) -> bool {
        let known = self.types.iter().map(|t| &t.def.name).chain(self.modules.iter().map(|m| &m.info.name)).chain(&self.reserved);
        known.into_iter().any(|n| n.eq_ignore_ascii_case(name))
    }

    /// What the numbers of a list mean.
    pub fn identify(&self, l: &Listed) -> Vec<Candidate> {
        let same = |a: &str, b: &str| !a.is_empty() && a.trim().eq_ignore_ascii_case(b.trim());
        let all = || {
            self.types.iter().enumerate().flat_map(|(ty, t)| {
                let own = (ty, None, t.source.lcsc.as_deref().unwrap_or(""), t.source.mpn.as_str());
                let rows = t.rows.iter().enumerate().map(move |(i, r)| (ty, Some(i), r.get("lcsc"), r.get("mpn")));
                std::iter::once(own).chain(rows)
            })
        };
        let to = |certain: bool| move |(ty, row, ..): (usize, Option<usize>, &str, &str)| Candidate { ty, row, certain };
        let by_lcsc: Vec<Candidate> = all().filter(|(.., lcsc, _)| same(lcsc, &l.lcsc)).map(to(true)).collect();
        if !by_lcsc.is_empty() {
            return self.with_value(by_lcsc, l);
        }
        let by_mpn: Vec<Candidate> = all().filter(|(.., mpn)| same(mpn, &l.mpn) || same(mpn, &l.value)).map(to(true)).collect();
        if !by_mpn.is_empty() {
            return self.with_value(by_mpn, l);
        }
        // A number that is not known here is that of another part.
        if !l.lcsc.is_empty() || !l.mpn.is_empty() || self.others.contains(&l.designator) {
            return Vec::new();
        }
        self.by_value(l)
    }

    /// Two packages may have the same product. One whose catalog has it with the value of the list knows more about it.
    fn with_value(&self, mut all: Vec<Candidate>, l: &Listed) -> Vec<Candidate> {
        // `value` of a resistor, `hertz` of a crystal; not the number, which all of them have
        let says = |c: &Candidate| {
            let mut cells = c.row.iter().flat_map(|r| &self.types[c.ty].rows[*r].cells).filter(|(column, _)| *column != "mpn");
            !l.value.is_empty() && cells.any(|(_, text)| text.eq_ignore_ascii_case(l.value.trim()))
        };
        if all.iter().any(says) {
            all.retain(says);
        }
        all
    }

    /// Resistors and capacitors are the same whoever makes them.
    fn by_value(&self, l: &Listed) -> Vec<Candidate> {
        let mut out = Vec::new();
        for (ty, t) in self.types.iter().enumerate() {
            if !l.designator.starts_with(t.def.class.prefix())
                || !matches!(t.def.class, PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor)
            {
                continue;
            }
            let Some(wanted) = values::of_class(&l.value, t.def.class) else { continue };
            let size = values::size_code(&l.footprint);
            let fits_size = |r: &Row| size.is_none() || values::size_code(r.get("footprint")).is_none_or(|s| Some(s) == size);
            for (i, r) in t.rows.iter().enumerate().filter(|(_, r)| fits_size(r)) {
                // What holds for all rows stands beside the table.
                let volts = cell(r, "volts").or(t.def.ratings.volts);
                let fits = |have: Option<f64>, want: Option<f64>, enough: fn(f64, f64) -> bool| match (want, have) {
                    (Some(want), Some(have)) => enough(have, want),
                    _ => true,
                };
                let value = values::loose(r.get("value")).zip(wanted.value).is_some_and(|(a, b)| values::equal(a, b));
                if value
                    && fits(volts, wanted.volts, |have, want| have >= want)
                    && fits(volts, l.bears, |have, want| have >= want)
                    && fits(cell(r, "tolerance"), wanted.tolerance, |have, want| have <= want)
                {
                    out.push(Candidate { ty, row: Some(i), certain: false });
                }
            }
        }
        out
    }
}

/// `50V` as 50, `1%` as 0.01
fn cell(r: &Row, column: &str) -> Option<f64> {
    nihilo_ir::Quantity::parse(r.get(column)).ok().map(|q| q.value)
}

/// The catalog of each part that has one.
fn catalogs(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for s in parse("", text, &mut Diags::default()) {
        let StmtKind::Node(part) = s.kind else { continue };
        let Some(name) = part.args.first().and_then(Arg::word) else { continue };
        for s in part.block.iter().flatten() {
            if let StmtKind::Node(n) = &s.kind
                && n.head.text == "catalog"
                && let Some(file) = n.args.first().and_then(Arg::str)
            {
                out.insert(name.to_string(), file.to_string());
            }
        }
    }
    out
}

fn rows(text: &str) -> Vec<Row> {
    let mut lines = crate::tables::records(text.trim_start_matches('\u{feff}'), ',').into_iter().filter(|r| !r[0].starts_with('#'));
    let Some(header) = lines.next() else { return Vec::new() };
    lines
        .map(|r| Row { cells: header.iter().map(|h| h.trim().to_string()).zip(r.into_iter().map(|c| c.trim().to_string())).collect() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Library {
        let mut notes = Diags::default();
        let l = Library::new(&Project::detached(), &mut notes);
        assert!(notes.0.is_empty(), "{notes:?}");
        l
    }

    fn names(l: &Library, listed: Listed) -> Vec<(String, String, bool)> {
        let of = |c: Candidate| {
            (l.types[c.ty].def.name.clone(), c.row.map_or(String::new(), |r| l.types[c.ty].rows[r].get("lcsc").to_string()), c.certain)
        };
        l.identify(&listed).into_iter().map(of).collect()
    }

    #[test]
    fn of_two_packages_with_a_product_the_one_with_its_value() {
        let l = library();
        let named = |value: &str| {
            let all = l.identify(&Listed { designator: "Y1".into(), lcsc: "C2682775".into(), value: value.into(), ..Default::default() });
            all.iter().map(|c| l.types[c.ty].def.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(named("8MHz"), ["Crystal3225"]);
        assert_eq!(named("").len(), 2);
        // A list may repeat the number where others have a value.
        let diode = |value: &str| Listed { designator: "D1".into(), lcsc: "C8598".into(), value: value.into(), ..Default::default() };
        assert_eq!((l.identify(&diode("B5819W SL")).len(), l.identify(&diode("1A")).len()), (2, 1));
    }

    #[test]
    fn numbers_and_values() {
        let l = library();
        let listed = |designator: &str, value: &str, lcsc: &str, mpn: &str| Listed {
            designator: designator.into(),
            value: value.into(),
            lcsc: lcsc.into(),
            mpn: mpn.into(),
            ..Default::default()
        };
        let of = |ty: &str, lcsc: &str| vec![(ty.to_string(), lcsc.to_string(), true)];
        assert_eq!(names(&l, listed("U1", "", "C5187096", "")), of("Ch32v003", ""));
        assert_eq!(names(&l, listed("R1", "100R", "C22775", "")), of("Res", "C22775"));
        assert_eq!(names(&l, listed("C1", "", "", "cl10c101jb8nnnc")), of("Cap", "C14858"));
        assert_eq!(names(&l, listed("Q1", "AO3400A", "", "")), of("Ao3400a", ""));
        assert_eq!(names(&l, listed("D1", "", "C12624", "")), of("Led", "C12624"));
        let caps = names(&l, listed("C1", "0.1uF 50V", "", ""));
        assert!(!caps.is_empty() && caps.iter().all(|(ty, _, certain)| ["Cap", "Cap100v"].contains(&&ty[..]) && !certain), "{caps:?}");
        assert_eq!(names(&l, listed("C1", "100nF 900V", "", "")), []);
        // A number of another part is not replaced by one with the same value.
        assert!(names(&l, listed("R1", "100R", "C999999", "")).is_empty());
        assert!(names(&l, listed("R1", "NE555", "", "")).is_empty());
    }

    /// The registry has no 0402, and none of its parts is one because of its value.
    #[test]
    fn a_value_has_the_size_that_the_list_names() {
        let l = library();
        let of = |footprint: &str| {
            let found =
                l.identify(&Listed { designator: "C1".into(), value: "1uF".into(), footprint: footprint.into(), ..Default::default() });
            let sizes = found.iter().map(|c| l.types[c.ty].rows[c.row.expect("a row")].get("footprint"));
            sizes.collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(" ")
        };
        // Whatever sizes there are, a name that says nothing leaves them all.
        let all = of("");
        assert!(all.contains("0603") && all.contains("0805") && of("Odd") == all, "{all}");
        assert_eq!((of("C_0603_1608Metric"), of("1608_C")), ("0603".into(), "0603".into()));
        assert_eq!((of("C_0402_1005Metric"), of("C1812")), (String::new(), String::new()));
    }
}
