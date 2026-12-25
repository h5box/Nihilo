//! Parts that differ in numbers only are one package with a catalog.

use nihilo_ir::{Design, Need, Range};
use nihilo_lang::{Package, Project, compile, describe};
use std::collections::BTreeMap;

/// Rows by product number: one leaves out its peak current and its capacitor.
const TABLE: &str = "\
mpn,vds,id,ipk,supply,vgs,height,cin,usd
FET-30,30V,5.8A,30A,1.8V..5.5V,-12V..12V,1.1mm,100nF,0.05
FET-60,60V,20A,,2.7V..3.6V,-20V..20V,0.9mm,,0.20
";

const PART: &str = r#"package "1.0.0"
part Fet {
    brief "transistor with a supply"
    class transistor
    catalog "fets.csv"
    source { maker "Works"; lcsc "C1"; cpl 0deg; datasheet "https://example.com/fet.pdf"; as-of "2026-12-24" }
    pin 1 G analog absolute vgs
    pin 2 S ground
    pin 3 D passive absolute -0.3V..30V max id
    pin 4 VDD power-in operating supply absolute -0.3V..6V
    need decoupling VDD cin
    rating { volts vds; amps id; peak-amps ipk }
    footprint "SOT" { dual 4 pitch 0.95mm span 2.4mm pad 0.6mm x 1mm; courtyard 3.4mm x 3.2mm }
    body 3mm x 1.4mm x height
}
"#;

fn project(part: &str, table: &str, main: &str) -> Project {
    let mut p = Project::detached();
    p.overlay.insert("hw/main.nhl".into(), main.into());
    let files = [("package.nhl", part), ("fets.csv", table)];
    let files = files.iter().map(|(n, t)| (n.to_string(), t.as_bytes().to_vec().into())).collect::<BTreeMap<_, _>>();
    p.registry.insert(Package { path: "own/fet".into(), files });
    p
}

fn built(part: &str, table: &str, parts: &str, wires: &str) -> Result<Design, Vec<String>> {
    let main = format!(
        "use own/fet\nuse passive\ndevice D {{\nnet VIN 5V\nnet V33 3.3V\nnet GND ground\n{parts}\n{wires}\nboard {{ size 40mm x 40mm }}\n}}"
    );
    let c = compile(&project(part, table, &main));
    let said: Vec<String> = c.diags.0.iter().filter(|d| d.is_error()).map(|d| format!("{} {}", d.code, d.message)).collect();
    if said.is_empty() { Ok(c.design.expect("a design without errors")) } else { Err(said) }
}

fn wired(name: &str) -> String {
    format!("{name}.G -- VIN\n{name}.S -- GND\n{name}.D -- VIN\n{name}.VDD -- V33\n")
}

#[test]
fn every_row_is_a_part_of_its_own() {
    let d =
        built(PART, TABLE, "a: Fet(\"FET-30\")\nb: Fet(mpn: \"FET-60\")\nc: Fet(\"FET-30\")", &(wired("a") + &wired("b") + &wired("c")))
            .unwrap();
    let of = |path: &str| {
        let i = d.parts.iter().position(|p| p.path == path).unwrap();
        (d.parts[i].def, d.def(i))
    };
    let ((ia, a), (ib, b)) = (of("a"), of("b"));
    assert_eq!((ia == ib, ia == of("c").0), (false, true));
    assert_eq!((a.ratings.volts, a.ratings.amps, a.ratings.peak_amps), (Some(30.0), Some(5.8), Some(30.0)));
    // An empty cell is no statement, neither zero nor the number of another row.
    assert_eq!((b.ratings.volts, b.ratings.amps, b.ratings.peak_amps), (Some(60.0), Some(20.0), None));
    assert_eq!((a.pins[3].operating, b.pins[3].operating), (Some(Range::new(1.8, 5.5)), Some(Range::new(2.7, 3.6))));
    assert_eq!((a.pins[0].absolute, b.pins[0].absolute), (Some(Range::new(-12.0, 12.0)), Some(Range::new(-20.0, 20.0))));
    assert_eq!((a.pins[2].max_amps, b.pins[2].max_amps), (Some(5.8), Some(20.0)));
    assert_eq!((a.body.size_mm.2, b.body.size_mm.2), (1.1, 0.9));
    assert!(matches!(a.needs[..], [Need::Decoupling { farads, .. }] if (farads - 100e-9).abs() < 1e-15));
    assert!(b.needs.is_empty());
    // What is added for a part follows its own row.
    let capacitors = |of: &str| d.parts.iter().filter(|p| p.path.starts_with(of) && p.path != of).count();
    assert_eq!((capacitors("a"), capacitors("b")), (1, 0));
}

#[test]
fn a_silent_attribute_goes_and_its_neighbours_stay() {
    let table = TABLE.replace("20A,,2.7V..3.6V,-20V..20V", "20A,,,");
    let d = built(PART, &table, "b: Fet(\"FET-60\")", &wired("b")).unwrap();
    let def = d.def(d.parts.iter().position(|p| p.path == "b").unwrap());
    assert_eq!((def.pins[3].operating, def.pins[3].absolute), (None, Some(Range::new(-0.3, 6.0))));
    assert_eq!(def.pins[0].absolute, None);
}

/// `draws` has a number like the others, and what stands behind `optional` is no number of it.
#[test]
fn a_silent_cell_takes_its_own_attribute_only() {
    let part = PART
        .replace("power-in operating supply", "power-in draws ipk operating supply")
        .replace("analog absolute vgs", "analog optional absolute vgs");
    let table = TABLE.replace("-20V..20V", "");
    let d = built(&part, &table, "a: Fet(\"FET-30\")\nb: Fet(\"FET-60\")", &(wired("a") + &wired("b"))).unwrap();
    let pins = |path: &str| &d.def(d.parts.iter().position(|p| p.path == path).unwrap()).pins;
    let (a, b) = (pins("a"), pins("b"));
    assert_eq!((a[3].draws_amps, b[3].draws_amps), (Some(30.0), None));
    assert_eq!((a[3].operating, b[3].operating), (Some(Range::new(1.8, 5.5)), Some(Range::new(2.7, 3.6))));
    assert_eq!((a[0].absolute, b[0].absolute), (Some(Range::new(-12.0, 12.0)), None));
    assert!(a[0].optional && b[0].optional);
}

#[test]
fn a_family_is_asked_which() {
    let said = built(PART, TABLE, "a: Fet", &wired("a")).unwrap_err();
    assert!(said.iter().any(|m| m == "E031 Fet is a family: which one?"), "{said:?}");
    let said = built(PART, TABLE, "a: Fet(\"FET-90\")", &wired("a")).unwrap_err();
    assert!(said.iter().any(|m| m.starts_with("E032 no Fet in the catalog with mpn FET-90")), "{said:?}");
}

/// Who names the product has said everything: its numbers are those of its row, whatever the parameters begin with.
#[test]
fn an_order_number_answers_all_other_questions() {
    let part = PART.replace("    catalog", "    param vds voltage at-least\n    param id current at-least 10A\n    catalog");
    let one = |args: &str| {
        built(&part, TABLE, &format!("a: Fet({args})"), &wired("a")).map(|d| (d.parts[0].source.mpn.clone(), d.parts[0].params["id"].value))
    };
    // It carries 5.8 A, less than what one gets who says nothing.
    assert_eq!(one("mpn: \"FET-30\""), Ok(("FET-30".into(), 5.8)));
    assert_eq!(one("25V"), Ok(("FET-60".into(), 20.0)));
    assert!(one("").unwrap_err()[0].contains("needs `vds`"));
    // But two answers that contradict each other are none.
    assert!(one("40V, mpn: \"FET-30\"").unwrap_err()[0].starts_with("E032"));
}

#[test]
fn a_wrong_cell_is_found_in_its_line() {
    let wrong = |from: &str, to: &str| {
        assert!(TABLE.contains(from));
        // Rows that nobody uses are read, too.
        built(PART, &TABLE.replace(from, to), "a: Fet(\"FET-30\")", &wired("a")).unwrap_err()
    };
    for (from, to, says) in [
        ("60V,20A", "60A,20A", "a voltage"),
        ("60V,20A", "-60V,20A", "line 3"),
        ("0.9mm", "tall", "a length"),
        ("0.9mm", "", "the size of the body"),
        ("2.7V..3.6V", "3.6V..2.7V", "line 3"),
        ("60V,20A", "60V,20", "a current"),
    ] {
        let said = wrong(from, to);
        assert!(said.iter().any(|m| m.contains("fets.csv, line 3") && m.contains(says)), "{to}: {said:?}");
    }
}

#[test]
fn a_mistake_of_the_definition_is_said_once() {
    let part = PART.replace("volts vds", "volts vdss");
    let said = built(&part, TABLE, "a: Fet(\"FET-30\")", &wired("a")).unwrap_err();
    assert_eq!(said, ["E021 expected a voltage, found `vdss`"]);
}

/// A column may be called like the attribute whose value it is.
#[test]
fn a_column_named_like_an_attribute() {
    let part = PART.replace("max id", "max max").replace("amps id", "amps max");
    let table = TABLE.replace("vds,id,", "vds,max,");
    let d = built(&part, &table, "b: Fet(\"FET-60\")", &wired("b")).unwrap();
    let def = d.def(d.parts.iter().position(|p| p.path == "b").unwrap());
    assert_eq!((def.pins[2].max_amps, def.ratings.amps), (Some(20.0), Some(20.0)));
}

#[test]
fn a_card_lists_the_products() {
    let info = describe(&project(PART, TABLE, ""), "own/fet").unwrap();
    assert_eq!(
        info.parts[0].products,
        [
            "FET-30: vds 30V, id 5.8A, ipk 30A, supply 1.8V..5.5V, vgs -12V..12V, height 1.1mm, cin 100nF",
            "FET-60: vds 60V, id 20A, supply 2.7V..3.6V, vgs -20V..20V, height 0.9mm",
        ]
    );
}
