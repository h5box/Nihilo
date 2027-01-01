//! What parts cost, by order number. A price changes from day to day and a part does not: in the package, each new price would
//! change what `nihilo.lock` holds fast. So the packages that come with the program have theirs in `registry/prices.csv`. A project may
//! have a `packages/prices.csv` of its own, whose rows count before those, and a `price` in a package before either.

use crate::partdef::{csv_fields, price_breaks};
use nihilo_ir::{Diag, Diags, Sourcing};
use std::collections::BTreeMap;

pub const PRICES_FILE: &str = "prices.csv";

const COLUMNS: [&str; 6] = ["lcsc", "maker", "mpn", "as_of", "usd", "note"];

/// Price by number of pieces, and the day on which somebody read it.
type Priced = (Vec<(u32, f64)>, String);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prices {
    /// By the number at LCSC.
    by_lcsc: BTreeMap<String, Priced>,
    /// By maker and order number, for what LCSC does not sell.
    by_mpn: BTreeMap<(String, String), Priced>,
}

impl Prices {
    /// Takes the rows of a table. Those of an earlier one with the same number go.
    pub fn read(&mut self, file: &str, text: &str, problems: &mut Diags) {
        let mut lines =
            nihilo_ir::lines(text.trim_start_matches('\u{feff}')).enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#'));
        let mut wrong = |line: usize, what: String| {
            let help = "docs/PARTS.md says what a table of prices holds";
            problems.push(Diag::error("E023", format!("{file}, line {}: {what}", line + 1)).help(help));
        };
        match lines.next() {
            Some((_, head)) if csv_fields(head).is_ok_and(|h| h == COLUMNS) => {}
            head => return wrong(head.map_or(0, |(i, _)| i), format!("the columns are {}", COLUMNS.join(","))),
        }
        let mut seen = Prices::default();
        for (i, line) in lines {
            if let Err(e) = seen.row(line) {
                wrong(i, e);
            }
        }
        self.by_lcsc.extend(seen.by_lcsc);
        self.by_mpn.extend(seen.by_mpn);
    }

    fn row(&mut self, line: &str) -> Result<(), String> {
        let Ok([lcsc, maker, mpn, as_of, usd, _]) = <[String; 6]>::try_from(csv_fields(line)?) else {
            return Err(format!("it needs {} fields", COLUMNS.len()));
        };
        let price = price_breaks(&usd)?;
        if price.is_empty() {
            return Err("there is no price; `usd` holds `1:0.12 100:0.09`".into());
        }
        if !is_day(&as_of) {
            return Err(format!("`{as_of}` is no day such as 2026-12-24, on which the price was read"));
        }
        let old = match (lcsc.is_empty(), maker.is_empty() || mpn.is_empty()) {
            (false, _) => self.by_lcsc.insert(lcsc.clone(), (price, as_of)).map(|_| lcsc),
            (true, false) => self.by_mpn.insert((maker, mpn.clone()), (price, as_of)).map(|_| mpn),
            (true, true) => return Err("it needs the number at LCSC, or the maker and its order number".into()),
        };
        old.map_or(Ok(()), |which| Err(format!("{which} is there twice")))
    }

    /// The order numbers that have a price: `C1234`, or maker and number as in `Feetech STS3215-C018`.
    pub fn orders(&self) -> impl Iterator<Item = String> {
        self.by_lcsc.keys().cloned().chain(self.by_mpn.keys().map(|(maker, mpn)| format!("{maker} {mpn}")))
    }

    /// Gives a part its price, if its package does not name one.
    pub fn fill(&self, s: &mut Sourcing) {
        if !s.price_usd.is_empty() {
            return;
        }
        let found = match &s.lcsc {
            Some(number) => self.by_lcsc.get(number),
            None => self.by_mpn.get(&(s.maker.clone(), s.mpn.clone())),
        };
        if let Some((price, as_of)) = found {
            s.price_usd.clone_from(price);
            s.as_of = Some(as_of.clone());
        }
    }
}

fn is_day(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(rows: &str) -> (Prices, Vec<String>) {
        let (mut p, mut d) = (Prices::default(), Diags::default());
        p.read("prices.csv", &format!("# by order number\n{}\n{rows}", COLUMNS.join(",")), &mut d);
        (p, d.0.into_iter().map(|d| format!("{} {}", d.code, d.message)).collect())
    }

    #[test]
    fn a_price_is_found_by_its_number() {
        let (mut p, said) = read("C1,Maker,ONE,2026-12-24,1:0.5 100:0.2,\n,\"Maker, Ltd.\",TWO,2026-12-25,10:3,from the shop\n");
        assert_eq!(said, [""; 0]);
        let of = |p: &Prices, lcsc: Option<&str>, maker: &str, mpn: &str| {
            let mut s = Sourcing { lcsc: lcsc.map(Into::into), maker: maker.into(), mpn: mpn.into(), ..Sourcing::default() };
            p.fill(&mut s);
            (s.price_usd, s.as_of)
        };
        let day = |d: &str| Some(d.to_string());
        assert_eq!(of(&p, Some("C1"), "", "another name"), (vec![(1, 0.5), (100, 0.2)], day("2026-12-24")));
        assert_eq!(of(&p, None, "Maker, Ltd.", "TWO"), (vec![(10, 3.0)], day("2026-12-25")));
        // The same letters of another maker are another part, and what LCSC sells goes by that number alone.
        assert_eq!(of(&p, None, "Other", "TWO"), (vec![], None));
        assert_eq!(of(&p, Some("C9"), "Maker, Ltd.", "TWO"), (vec![], None));
        // The table of a project counts before ours, row by row.
        p.read("own", &format!("{}\nC1,,,2027-01-01,1:0.4,", COLUMNS.join(",")), &mut Diags::default());
        assert_eq!(of(&p, Some("C1"), "", ""), (vec![(1, 0.4)], day("2027-01-01")));
        assert_eq!(of(&p, None, "Maker, Ltd.", "TWO").0, [(10, 3.0)]);
        // What the package says itself stays, day and all.
        let mut own = Sourcing { lcsc: Some("C1".into()), price_usd: vec![(1, 9.0)], ..Sourcing::default() };
        p.fill(&mut own);
        assert_eq!((own.price_usd, own.as_of), (vec![(1, 9.0)], None));
    }

    #[test]
    fn a_wrong_row_is_told() {
        for (row, told) in [
            ("C1,,,2026-12-24,cheap,", "`cheap` is not `quantity:price`"),
            ("C1,,,2026-12-24,1:-2,", "-2 USD is no price"),
            ("C1,,,2026-12-24,,", "there is no price; `usd` holds `1:0.12 100:0.09`"),
            ("C1,,,yesterday,1:2,", "`yesterday` is no day such as 2026-12-24, on which the price was read"),
            (",Maker,,2026-12-24,1:2,", "it needs the number at LCSC, or the maker and its order number"),
            ("C1,,,2026-12-24,1:2", "it needs 6 fields"),
        ] {
            assert_eq!(read(row).1, [format!("E023 prices.csv, line 3: {told}")]);
        }
        assert_eq!(read("C1,,,2026-12-24,1:2,\nC1,,,2026-12-24,1:3,").1, ["E023 prices.csv, line 4: C1 is there twice"]);
        let mut d = Diags::default();
        Prices::default().read("prices.csv", "lcsc,usd\nC1,1:2", &mut d);
        assert_eq!(d.0[0].message, "prices.csv, line 1: the columns are lcsc,maker,mpn,as_of,usd,note");
    }
}
