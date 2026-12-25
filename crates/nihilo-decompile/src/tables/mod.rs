//! Bills of materials and placement lists of the usual programs.

mod columns;
mod grid;

use crate::intake::{File, Kind};
use columns::Column;
use grid::Grid;
pub use grid::records;
use nihilo_ir::{Diag, Diags, Face};
use std::collections::BTreeMap;

/// What the lists say about one part. Texts are empty where they say nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    pub designator: String,
    pub value: String,
    pub footprint: String,
    pub lcsc: String,
    pub mpn: String,
    pub maker: String,
    pub description: String,
    /// As written, in units of `unit` millimetres if the list names one.
    pub at: Option<(f64, f64)>,
    pub unit: Option<f64>,
    /// Place of pad 1, in the same unit.
    pub first: Option<(f64, f64)>,
    /// How many pads it has.
    pub pads: Option<usize>,
    pub rot: Option<f64>,
    pub side: Option<Face>,
    /// The bill of materials says that it is not fitted.
    pub absent: bool,
    /// Volts that a part has to be made for where this one stands, if the list alone led to one that is not.
    pub bears: Option<f64>,
}

impl Listed {
    /// What the part is, in the words of the list.
    pub fn told(&self) -> String {
        [&self.value, &self.mpn, &self.lcsc].into_iter().find(|t| !t.is_empty()).cloned().unwrap_or_default()
    }
}

/// All lists together.
#[derive(Clone, Debug, Default)]
pub struct Lists {
    pub parts: Vec<Listed>,
    /// Files with positions.
    pub placement: Vec<String>,
    /// Files with what to buy.
    pub materials: Vec<String>,
}

pub fn is_table(text: &str) -> bool {
    grid::read(text).is_some()
}

const LARGEST_LIST: usize = 20_000;

pub fn read(files: &[File], notes: &mut Diags) -> Lists {
    let mut lists = Lists::default();
    let (mut placed, mut bought) = (Vec::new(), Vec::new());
    for f in files.iter().filter(|f| f.kind == Kind::Table) {
        let Some(grid) = grid::read(&f.text) else { continue };
        let rows = rows(&grid, f.name());
        if rows.iter().any(|r| r.at.is_some()) {
            lists.placement.push(f.path.clone());
            placed.extend(rows);
        } else {
            lists.materials.push(f.path.clone());
            bought.extend(rows);
        }
    }
    if placed.len() + bought.len() > LARGEST_LIST {
        notes.push(Diag::warning("D003", format!("the lists name more than {LARGEST_LIST} parts; they are not used")));
        return Lists::default();
    }
    drop_repeated(&mut placed);
    lists.parts = merged(placed, bought, notes);
    lists
}

/// The same list may be there twice, as text and as CSV.
fn drop_repeated(rows: &mut Vec<Listed>) {
    let mm = |r: &Listed| r.at.map(|(x, y)| (x * r.unit.unwrap_or(1.0), y * r.unit.unwrap_or(1.0)));
    let mut kept: Vec<Listed> = Vec::with_capacity(rows.len());
    let mut by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for r in rows.drain(..) {
        let same = |k: &Listed| match (mm(k), mm(&r)) {
            (Some(a), Some(b)) => (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01 && k.side == r.side,
            _ => true,
        };
        let known = by_name.entry(r.designator.clone()).or_default();
        if !known.iter().any(|i| same(&kept[*i])) {
            known.push(kept.len());
            kept.push(r);
        }
    }
    *rows = kept;
}

/// Adds to every placed part what the bill of materials says of it.
fn merged(mut placed: Vec<Listed>, bought: Vec<Listed>, notes: &mut Diags) -> Vec<Listed> {
    let mut of: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, p) in placed.iter().enumerate() {
        of.entry(p.designator.clone()).or_default().push(i);
    }
    for b in bought {
        let Some(known) = of.get(&b.designator) else {
            of.insert(b.designator.clone(), vec![placed.len()]);
            placed.push(b);
            continue;
        };
        for i in known {
            let p = &mut placed[*i];
            let (here, there) = (crate::values::loose(&p.value), crate::values::loose(&b.value));
            if let (Some(here), Some(there)) = (here, there)
                && !crate::values::equal(here, there)
            {
                let text =
                    format!("{}: the lists disagree on the value, `{}` and `{}`; the latter is used", b.designator, p.value, b.value);
                notes.push(Diag::warning("D013", text).about(b.designator.as_str()));
            }
            for (to, from) in [
                (&mut p.value, &b.value),
                (&mut p.footprint, &b.footprint),
                (&mut p.lcsc, &b.lcsc),
                (&mut p.mpn, &b.mpn),
                (&mut p.maker, &b.maker),
                (&mut p.description, &b.description),
            ] {
                if !from.is_empty() {
                    to.clone_from(from);
                }
            }
            p.absent |= b.absent;
        }
    }
    placed
}

fn rows(grid: &Grid, file: &str) -> Vec<Listed> {
    let mut out = Vec::new();
    let side_of_file = side_of_file(file);
    for cells in &grid.rows {
        let get = |c: Column| grid.find(c).and_then(|i| cells.get(i)).map_or("", |c| c.trim());
        let number = |c: Column| columns::length(get(c), grid.unit_of(c));
        let place = |x: Column, y: Column| number(x).zip(number(y)).filter(|(x, y)| x.1 == y.1).map(|(x, y)| ((x.0, y.0), x.1));
        let first = place(Column::FirstX, Column::FirstY);
        let at = place(Column::X, Column::Y).or(first);
        let rot = get(Column::Rotation);
        let mirrored = rot.starts_with(['M', 'm']) || columns::is_yes(get(Column::Mirror));
        let side = columns::side(get(Column::Side)).or(side_of_file);
        let supplier = get(Column::Supplier);
        let part = Listed {
            designator: String::new(),
            value: first_of([get(Column::Value), get(Column::Comment)]),
            footprint: get(Column::Footprint).to_string(),
            lcsc: first_of([get(Column::Lcsc), supplier]).split_whitespace().find(|w| is_lcsc(w)).unwrap_or("").to_uppercase(),
            mpn: get(Column::Mpn).to_string(),
            maker: get(Column::Maker).to_string(),
            description: get(Column::Description).to_string(),
            at: at.map(|a| a.0),
            unit: at.and_then(|a| a.1),
            first: first.filter(|f| at.is_some_and(|a| a.1 == f.1)).map(|f| f.0),
            pads: get(Column::Pads).parse().ok().filter(|n| *n > 0),
            rot: columns::decimal(rot.trim_start_matches(['M', 'R', 'm', 'r']).trim_end_matches(['°', 'd', 'e', 'g', ' '])),
            side: if mirrored { Some(Face::Bottom) } else { side },
            absent: columns::is_yes(get(Column::Absent))
                || columns::is_no(get(Column::Fitted))
                || columns::is_absent(get(Column::Value))
                || columns::is_absent(get(Column::Comment)),
            bears: None,
        };
        for designator in designators(get(Column::Designator)) {
            out.push(Listed { designator, ..part.clone() });
        }
    }
    out
}

fn first_of(texts: [&str; 2]) -> String {
    texts.into_iter().find(|t| !columns::is_blank(t)).unwrap_or_default().to_string()
}

/// `C14663`
pub fn is_lcsc(word: &str) -> bool {
    let digits = word.strip_prefix(['C', 'c']).unwrap_or("");
    (2..=10).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Lists of one side have the side in their name.
fn side_of_file(name: &str) -> Option<Face> {
    let name = name.to_ascii_lowercase();
    let (stem, extension) = name.rsplit_once('.').unwrap_or((&name, ""));
    match extension {
        "mnt" => return Some(Face::Top),
        "mnb" => return Some(Face::Bottom),
        _ => {}
    }
    let word = |w: &str| stem.split(|c: char| !c.is_ascii_alphanumeric()).any(|s| s == w);
    match (word("top") || word("front"), word("bottom") || word("bot") || word("back")) {
        (true, false) => Some(Face::Top),
        (false, true) => Some(Face::Bottom),
        _ => None,
    }
}

/// `C1, C2 C5`, `R1-R4`
fn designators(cell: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in cell.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '，' | '、')).filter(|w| !w.is_empty()) {
        match range(word) {
            Some(many) => out.extend(many),
            None => out.push(word.to_string()),
        }
    }
    out
}

fn range(word: &str) -> Option<Vec<String>> {
    let (from, to) = ["...", "..", "-", "~", "–"].iter().find_map(|s| word.split_once(s))?;
    let split = |w: &str| {
        let digits = w.bytes().rev().take_while(u8::is_ascii_digit).count();
        let (prefix, number) = w.split_at(w.len() - digits);
        Some((prefix.to_string(), number.parse::<u32>().ok()?))
    };
    let ((prefix, first), (other, last)) = (split(from)?, split(to)?);
    let same = !prefix.is_empty() && (other == prefix || other.is_empty());
    (same && first < last && last - first < 1000).then(|| (first..=last).map(|n| format!("{prefix}{n}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lists(files: &[(&str, &str)]) -> (Lists, Diags) {
        let files: Vec<(String, Vec<u8>)> = files.iter().map(|(n, t)| (n.to_string(), t.as_bytes().to_vec())).collect();
        let (files, notes) = crate::intake::take(&files);
        assert!(!notes.has_errors(), "{notes:?}");
        assert!(
            files.iter().all(|f| f.kind == Kind::Table),
            "{:?}",
            files.iter().map(|f| (f.name().to_string(), f.kind)).collect::<Vec<_>>()
        );
        let mut notes = Diags::default();
        (read(&files, &mut notes), notes)
    }

    /// Position in mm, angle and side.
    fn place(l: &Listed) -> (f64, f64, f64, Option<Face>) {
        let (x, y) = l.at.unwrap();
        let unit = l.unit.unwrap_or(1.0);
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        (round(x * unit), round(y * unit), l.rot.unwrap(), l.side)
    }

    #[test]
    fn our_own() {
        let bom = "Comment,Designator,Footprint,JLCPCB Part #\n100nF,\"C1,C2\",C0603,C14663\nCH32V003F4P6,U1,TSSOP-20,C5187096\n";
        let cpl = "Designator,Mid X,Mid Y,Layer,Rotation\nC1,12.4000,8.1000,T,90\nC2,1,2,B,0\nU1,20,10,T,270\n";
        let (l, notes) = lists(&[("a-bom.csv", bom), ("a-cpl.csv", cpl)]);
        assert!(notes.0.is_empty(), "{notes:?}");
        assert_eq!(l.parts.len(), 3);
        assert_eq!((l.parts[1].designator.as_str(), l.parts[1].value.as_str(), l.parts[1].lcsc.as_str()), ("C2", "100nF", "C14663"));
        assert_eq!(place(&l.parts[0]), (12.4, 8.1, 90.0, Some(Face::Top)));
        assert_eq!(place(&l.parts[1]), (1.0, 2.0, 0.0, Some(Face::Bottom)));
        assert_eq!((l.placement.len(), l.materials.len()), (1, 1));
    }

    #[test]
    fn kicad() {
        let csv = "Ref,Val,Package,PosX,PosY,Rot,Side\n\"C1\",\"1uF 10V\",\"1005_C\",156.022970,-94.994796,45.000000,bottom\n";
        let l = lists(&[("StickHub-pos.csv", csv)]).0;
        assert_eq!(place(&l.parts[0]), (156.023, -94.995, 45.0, Some(Face::Bottom)));
        assert_eq!((l.parts[0].value.as_str(), l.parts[0].footprint.as_str(), l.parts[0].unit), ("1uF 10V", "1005_C", None));
        let ascii = "### Footprint positions - created on Wed 23 Dec 2026 08:02:45 AM UTC ###\n### Printed by KiCad version 7.0.11\n\
            ## Unit = inches, Angle = deg.\n## Side : all\n# Ref     Val               Package    PosX       PosY       Rot  Side\n\
            C1        1uF_10V           1005_C     6.1426    -3.7400   45.0000  bottom\nU2        CP2102            QFN  1.0  2.0  -90.0  top\n## End\n";
        let l = lists(&[("a.pos", ascii)]).0;
        assert_eq!(l.parts.len(), 2);
        assert_eq!(place(&l.parts[0]), (156.022, -94.996, 45.0, Some(Face::Bottom)));
        assert_eq!(place(&l.parts[1]), (25.4, 50.8, -90.0, Some(Face::Top)));
        let bom = "\"Id\";\"Designator\";\"Footprint\";\"Quantity\";\"Designation\";\"Supplier and ref\";\n1;\"R1,R3,R2\";\"R_0603\";3;\"10k\";;;\n2;\"U1\";\"SOIC-8\";1;\"NE555\";\"LCSC C7593\";;\n";
        let l = lists(&[("a.csv", bom)]).0;
        assert_eq!(l.parts.iter().map(|p| p.designator.as_str()).collect::<Vec<_>>(), ["R1", "R3", "R2", "U1"]);
        assert_eq!((l.parts[0].value.as_str(), l.parts[3].lcsc.as_str()), ("10k", "C7593"));
        let fields = "\"Reference\",\"Value\",\"Datasheet\",\"Footprint\",\"Qty\",\"DNP\",\"LCSC\"\n\"C1,C2\",\"100n\",\"~\",\"Capacitor_SMD:C_0603_1608Metric\",\"2\",\"\",\"C14663\"\n\"J1\",\"USB\",\"~\",\"x\",\"1\",\"DNP\",\"\"\n";
        let l = lists(&[("b.csv", fields)]).0;
        assert_eq!(l.parts.iter().map(|p| p.absent).collect::<Vec<_>>(), [false, false, true]);
    }

    #[test]
    fn altium() {
        let csv = "Altium Designer Pick and Place Locations\nC:\\Work\\Board.csv\n\n========================\nFile Design Information:\n\nDate:       01.02.20\nTime:       10:11\nRevision:   Not in VersionControl\nVariant:    No variations\nUnits used: mm\n\n\
            \"Designator\",\"Comment\",\"Layer\",\"Footprint\",\"Center-X(mm)\",\"Center-Y(mm)\",\"Rotation\",\"Description\"\n\"C7\",\"100nF\",\"BottomLayer\",\"CAPC1608X90N\",\"12.7000\",\"25.4000\",\"270\",\"Capacitor, X7R\"\n";
        let l = lists(&[("Pick Place for Board.csv", csv)]).0;
        assert_eq!(place(&l.parts[0]), (12.7, 25.4, 270.0, Some(Face::Bottom)));
        assert_eq!(l.parts[0].unit, Some(1.0));
        let old = "Designator Footprint          Mid X         Mid Y         Ref X         Ref Y         Pad X         Pad Y TB      Rotation Comment   \n\n\
            HEAD       KEY-98KSC   -1968.504mil  -4133.858mil        890mil       5190mil  -1968.504mil  -4133.858mil  T          0.00           \n\
            R260       0805_REFL    2874.992mil   2105.008mil       2875mil       2105mil   2874.992mil   2067.008mil  B         90.00 1K 1%     \n";
        let l = lists(&[("Pick_Place.txt", old)]).0;
        assert_eq!(place(&l.parts[1]), (73.025, 53.467, 90.0, Some(Face::Bottom)));
        assert_eq!((l.parts[1].value.as_str(), l.parts[0].value.as_str()), ("1K 1%", ""));
        assert_eq!(l.parts[1].first, Some((2874.992, 2067.008)));
        let bom = "Comment;Description;Designator;Footprint;LibRef;Quantity;Manufacturer 1;Manufacturer Part Number 1;Supplier Part Number 1\n\
            10k;Resistor;\"R1; R2\";RESC1608;Res;2;Yageo;RC0603FR-0710KL;C98220\n";
        let l = lists(&[("bom.csv", bom)]).0;
        assert_eq!((l.parts[1].mpn.as_str(), l.parts[1].maker.as_str(), l.parts[1].lcsc.as_str()), ("RC0603FR-0710KL", "Yageo", "C98220"));
    }

    #[test]
    fn easyeda() {
        let pick = "Designator\tFootprint\tMid X\tMid Y\tRef X\tRef Y\tPad X\tPad Y\tPins\tLayer\tRotation\tComment\nC1\tC0603\t12.7mm\t-10.16mm\t12.7mm\t-10.16mm\t11.95mm\t-10.16mm\t2\tT\t0\t100nF\n";
        let mut utf16 = vec![0xff, 0xfe];
        utf16.extend(pick.encode_utf16().flat_map(u16::to_le_bytes));
        let bom = "ID\tName\tDesignator\tFootprint\tQuantity\tManufacturer Part\tManufacturer\tSupplier\tSupplier Part\n1\t100nF\tC1\tC0603\t1\tCC0603KRX7R9BB104\tYAGEO\tLCSC\tC14663\n";
        let (files, _) = crate::intake::take(&[("pick.csv".into(), utf16), ("BOM.csv".into(), bom.into())]);
        let l = read(&files, &mut Diags::default());
        assert_eq!(l.parts.len(), 1);
        assert_eq!(place(&l.parts[0]), (12.7, -10.16, 0.0, Some(Face::Top)));
        let p = &l.parts[0];
        assert_eq!((p.first, p.pads), (Some((11.95, -10.16)), Some(2)));
        assert_eq!(
            (p.lcsc.as_str(), p.mpn.as_str(), p.maker.as_str(), p.value.as_str()),
            ("C14663", "CC0603KRX7R9BB104", "YAGEO", "100nF")
        );
    }

    #[test]
    fn others() {
        let mnt = "C1  10.16 20.32  90 100n C0603\nIC1  5.08  7.62 180  SO08\nR1 1.00 2.00   0 4k7 R0603\n";
        let l = lists(&[("board.mnb", mnt)]).0;
        assert_eq!(place(&l.parts[0]), (10.16, 20.32, 90.0, Some(Face::Bottom)));
        assert_eq!((l.parts[1].value.as_str(), l.parts[1].footprint.as_str()), ("", "SO08"));
        let pcb = "# $Id$\n# PcbXY Version 1.0\n# RefDes, Description, Value, X, Y, rotation, top/bottom\n# X,Y in mils.  rotation in degrees.\n# ----\nJ2,\"3 TERM BLOCK\",\"DK ED1602-ND\",1501.00,375.00,180,top\n";
        let l = lists(&[("LED.xy", pcb)]).0;
        assert_eq!(place(&l.parts[0]), (38.125, 9.525, 180.0, Some(Face::Top)));
        let comma = "Bauteil;Wert;X;Y;Drehung\nR1;10k;12,5;3,25;90\n";
        let l = lists(&[("Liste.csv", comma)]).0;
        assert_eq!(place(&l.parts[0]), (12.5, 3.25, 90.0, None));
        assert_eq!(designators("R1-R3, C5 C7;U1"), ["R1", "R2", "R3", "C5", "C7", "U1"]);
        assert_eq!(designators("SW-A1"), ["SW-A1"]);
    }

    #[test]
    fn lists_that_disagree() {
        let bom = "Comment,Designator\n10uF,C1\n0.1uF,C2\n";
        let cpl = "Designator,Mid X,Mid Y,Layer,Rotation,Comment\nC1,1,2,T,90,100nF\nC2,3,4,T,90,100nF\n";
        let (l, notes) = lists(&[("bom.csv", bom), ("cpl.csv", cpl)]);
        assert_eq!(notes.0.len(), 1, "{notes:?}");
        assert_eq!(notes.0[0].subject, ["C1"]);
        assert_eq!(l.parts[0].value, "10uF");
        // The same list as text and as CSV.
        let again = cpl.replace(',', "\t");
        assert_eq!(lists(&[("cpl.csv", cpl), ("cpl.txt", &again)]).0.parts.len(), 2);
    }

    #[test]
    fn other_texts_are_no_lists() {
        for text in [
            "",
            "Hello, world\n",
            "Name, Title\nA, B\n",
            "int main() { return 0; }\n",
            "1 2 3 4\n5 6 7 8\n",
            "Part 1 of the report\nX is unknown, Y too\n",
        ] {
            assert!(!is_table(text), "{text:?}");
        }
    }
}
