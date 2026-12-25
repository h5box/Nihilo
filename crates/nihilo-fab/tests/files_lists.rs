//! The lists for assembler and buyer, against a second calculation and against what is
//! known of the factory's own drawings; the archive; file names.

mod files;

use files::*;
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

type Rows = Vec<Vec<String>>;

/// Rows of a CSV file, read strictly after RFC 4180.
fn csv(text: &str) -> Rows {
    let (mut rows, mut row, mut cell) = (Rows::new(), Vec::new(), String::new());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                assert!(cell.is_empty(), "a quote inside a cell of {text}");
                loop {
                    match chars.next().expect("a quote is left open") {
                        '"' if chars.next_if_eq(&'"').is_some() => cell.push('"'),
                        '"' => break,
                        c => cell.push(c),
                    }
                }
                assert!(matches!(chars.peek(), Some(',' | '\r')), "text behind a quote");
            }
            ',' => row.push(std::mem::take(&mut cell)),
            '\r' => {
                assert_eq!(chars.next(), Some('\n'), "a line that does not end with both characters");
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\n' => panic!("a line that ends too early in {text}"),
            c => cell.push(c),
        }
    }
    assert!(row.is_empty() && cell.is_empty(), "the last line does not end");
    assert!(rows.iter().all(|r| r.len() == rows[0].len()), "rows of different length");
    rows
}

struct Lists {
    bom: Rows,
    cpl: Rows,
    purchase: Rows,
}

/// Header checked and taken off.
fn lists(d: &Design, l: &Layout) -> Lists {
    let files: BTreeMap<String, Vec<u8>> = nihilo_fab::factory_files(d, l).into_iter().collect();
    let read = |name: String, header: &str| {
        let text = String::from_utf8(files[&name].clone()).unwrap();
        let (first, rest) = text.split_once("\r\n").unwrap();
        assert_eq!(first, header);
        csv(rest)
    };
    let name = nihilo_fab::file_name(d);
    Lists {
        bom: read(format!("{name}-bom.csv"), "Comment,Designator,Footprint,JLCPCB Part #"),
        cpl: read(format!("{name}-cpl.csv"), "Designator,Mid X,Mid Y,Layer,Rotation"),
        purchase: read(
            "purchase.csv".into(),
            "Fitted by,Designator,Comment,Description,Per device,Buy,Unit USD,Total USD,Price from,Maker,Maker part #,LCSC part #,Supplier,Datasheet",
        ),
    }
}

/// How the factory draws a part: what has to be added to our angle, and where the
/// middle of its drawing lies in our footprint. Found by laying the drawings over our
/// pads on 2026-12-23.
const DRAWN: &[(&str, f64, (f64, f64))] = &[
    ("C81598", 0.0, (0.0, 0.0)),
    ("C20917", 180.0, (0.0, 0.0)),
    ("C15127", 180.0, (0.0, 0.0)),
    ("C51118", 270.0, (0.0, 0.0)),
    ("C14663", 0.0, (0.0, 0.0)),
    ("C15850", 0.0, (0.0, 0.0)),
    ("C5187096", 270.0, (0.0, 0.0)),
    ("C2691448", 270.0, (0.0, 0.0)),
    ("C12624", 0.0, (0.0, 0.0)),
    ("C2286", 0.0, (0.0, 0.0)),
    ("C94599", 270.0, (0.0, 0.0)),
    ("C25804", 0.0, (0.0, 0.0)),
    ("C2909890", 0.0, (0.0, 0.0)),
    ("C151296", 0.0, (0.0, 0.0)),
    ("C82044", 0.0, (0.0, 0.0)),
    ("C100024", 180.0, (0.0, 0.0)),
    ("C318884", 0.0, (0.0, 0.0)),
    ("C165948", 0.0, (0.0, 1.4)),
    ("C52917433", 0.0, (0.0, 0.0)),
];

/// Where pin 1 or the cathode is in the factory's drawing at angle 0, as the drawings
/// themselves and the articles about them say.
const PIN_1: &[(&str, (f64, f64))] = &[
    ("C81598", (-1.0, 0.0)),
    ("C12624", (-1.0, 0.0)),
    ("C2286", (-1.0, 0.0)),
    ("C151296", (-1.0, 0.0)),
    ("C82044", (-1.0, 0.0)),
    ("C20917", (1.0, -1.0)),
    ("C15127", (1.0, -1.0)),
    ("C100024", (1.0, -1.0)),
    ("C51118", (-1.0, -1.0)),
    ("C5187096", (-1.0, -1.0)),
    ("C2909890", (-1.0, 1.0)),
    ("C318884", (-1.0, 1.0)),
    ("C52917433", (-1.0, 1.0)),
];

/// Parts for the assembler, by the words of docs/FAB.md: not those fitted by hand, not
/// those without a number, not bare copper.
fn for_assembler(d: &Design) -> Vec<(PartId, &Part, &str)> {
    let mut out = Vec::new();
    for (id, p) in d.parts.iter().enumerate() {
        let class = d.defs[p.def].class;
        if class == PartClass::Harness || class == PartClass::TestPoint || p.source.by_hand || p.source.cpl.is_none() {
            continue;
        }
        out.extend(p.source.lcsc.as_deref().map(|number| (id, p, number)));
    }
    out
}

/// Position and angle after the formulas of the facts. For the solder side they are in
/// the angle of KiCad, which turns a part over the other way.
fn listed(p: &Placement, turn: f64, (cx, cy): (f64, f64)) -> (f64, f64, f64) {
    match p.face {
        Face::Top => {
            let (s, c) = p.rot_deg.to_radians().sin_cos();
            (p.x_mm + cx * c - cy * s, p.y_mm + cx * s + cy * c, p.rot_deg + turn)
        }
        Face::Bottom => {
            let a = p.rot_deg - 180.0;
            let (s, c) = a.to_radians().sin_cos();
            (p.x_mm + cx * c + cy * s, p.y_mm + cx * s - cy * c, 180.0 - a + turn)
        }
    }
}

fn number(cell: &str) -> f64 {
    cell.parse().unwrap_or_else(|_| panic!("{cell} is not a number"))
}

/// Compares both lists with what the design and the facts say.
fn check_lists(d: &Design, l: &Layout, lists: &Lists) {
    let mut want: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (_, p, number) in for_assembler(d) {
        want.entry(number).or_default().insert(&p.refdes);
    }
    let mut seen: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for row in &lists.bom {
        let names: Vec<&str> = row[1].split(',').collect();
        assert!(names.len() <= 200, "{} designators in a row", names.len());
        for name in names {
            assert!(seen.entry(&row[3]).or_default().insert(name), "{name} is there twice");
        }
    }
    assert_eq!(seen, want);

    let mut left: BTreeMap<&str, &Vec<String>> = lists.cpl.iter().map(|r| (r[0].as_str(), r)).collect();
    assert_eq!(left.len(), lists.cpl.len(), "a designator is there twice");
    for (id, p, number_) in for_assembler(d) {
        let row = left.remove(p.refdes.as_str()).unwrap_or_else(|| panic!("{} is missing", p.refdes));
        let at = l.placements.iter().find(|at| at.part == id).unwrap();
        let (_, turn, middle) = DRAWN.iter().find(|(n, ..)| *n == number_).copied().unwrap_or((number_, 0.0, (0.0, 0.0)));
        let known = DRAWN.iter().any(|(n, ..)| *n == number_) || matches!(d.def(id).class, PartClass::Resistor | PartClass::Capacitor);
        assert!(known, "nothing is known of {number_}");
        let (x, y, angle) = listed(at, turn, middle);
        assert!((number(&row[1]) - x).abs() < 5.1e-5 && (number(&row[2]) - y).abs() < 5.1e-5, "{row:?}: {x} {y}");
        let off = (number(&row[4]) - angle).rem_euclid(360.0);
        assert!(off.min(360.0 - off) < 1e-3 && (0.0..360.0).contains(&number(&row[4])), "{row:?}: {angle}");
        assert_eq!(row[3], if at.face == Face::Top { "T" } else { "B" });
        assert!(row[1..3].iter().all(|c| c.split('.').nth(1).is_some_and(|digits| digits.len() == 4)), "{row:?}");
    }
    assert!(left.is_empty(), "{left:?}");
}

/// Lays the factory's drawing where the list says and looks whether its pin 1 comes to
/// lie on ours. Returns how many parts could be examined.
fn check_directions(d: &Design, l: &Layout, lists: &Lists) -> usize {
    let mut examined = 0;
    for (id, p, number_) in for_assembler(d) {
        let Some((_, pin)) = PIN_1.iter().find(|(n, _)| *n == number_) else { continue };
        let row = lists.cpl.iter().find(|r| r[0] == p.refdes).unwrap();
        // The drawing is turned as its own side shows it; from the top, the solder side
        // is a mirror image.
        let (s, c) = number(&row[4]).to_radians().sin_cos();
        let (x, y) = (pin.0 * c - pin.1 * s, pin.0 * s + pin.1 * c);
        let drawn = if row[3] == "B" { (-x, y) } else { (x, y) };
        let at = l.placement(id).unwrap();
        let pad = &d.footprint(id).pads[0];
        assert_eq!(pad.num, "1", "{}", p.refdes);
        let (there, middle) = (at.apply((pad.x, pad.y)), (number(&row[1]), number(&row[2])));
        let ours = (there.0 - middle.0, there.1 - middle.1);
        let cos = (ours.0 * drawn.0 + ours.1 * drawn.1) / ours.0.hypot(ours.1) / drawn.0.hypot(drawn.1);
        assert!(cos > 0.9, "{}: our pin 1 is towards {ours:?}, that of the factory towards {drawn:?}", p.refdes);
        examined += 1;
    }
    examined
}

#[test]
fn real_boards() {
    let (d, l) = sentinel_board();
    let all = lists(d, l);
    check_lists(d, l, &all);
    assert_eq!(check_directions(d, l, &all), 10);
    let row = |cells: [&str; 4]| cells.map(String::from).to_vec();
    assert!(all.bom.contains(&row(["100nF", "C2,C3,C4,C5", "C0603", "C14663"])), "{:?}", all.bom);
    assert!(all.bom.contains(&row(["220R", "R1", "R0603", "C22962"])));
    assert!(all.bom.contains(&row(["5.1k", "R9,R10", "R0603", "C23186"])));
    assert!(all.bom.contains(&row(["CH32V003F4P6", "U2", "TSSOP-20", "C5187096"])));
    // The display is fitted by hand, and its pins with it, though the assembler puts the
    // same pin header on as J1.
    assert!(!all.cpl.iter().any(|r| r[0].starts_with("U3") || r[0].starts_with("TP")));
    assert!(all.cpl.iter().any(|r| r[0] == "J1"));
    // The socket sits at the lower edge; the factory measures from the middle of its own
    // drawing, 1.4 mm further in.
    let usb = all.cpl.iter().find(|r| r[0] == "J2").unwrap();
    assert_eq!(usb[1..], ["25.0000", "4.5850", "T", "0"].map(String::from));

    // Both sides, angles that are nowhere special.
    let (d, l) = lantern_board();
    let all = lists(d, l);
    check_lists(d, l, &all);
    assert_eq!(check_directions(d, l, &all), 6);
    assert!(all.cpl.iter().any(|r| r[3] == "B"));
}

/// Every part of the library on both sides and at many angles.
#[test]
fn whole_library() {
    let parts = "Header4 UsbC Diode4148 Esd5z5v0 Smf5v0a Ws2812b LevelShift Ch32v003 Ap2112k33 Sht40 Mlt8530 Button Ao3400a Ao3401a Led(green) \
         Led(red)";
    let uses = "connector/header connector/usb-c diode/1n4148w diode/esd5z5v0 diode/smf5v0a led/ws2812b led/indicator logic/level-shift \
                mcu/ch32v003 power/ap2112k sensor/sht40 sounder/mlt8530 switch/ts1187a transistor/ao3400a transistor/ao3401a";
    let mut source: String = uses.split(' ').map(|u| format!("use {u}\n")).collect();
    source += "device All { net GND ground\n board { size 100mm x 100mm }\n";
    source.extend(parts.split(' ').enumerate().map(|(i, p)| format!("p{i}: {p}\n")));
    source += "}";
    let mut project = nihilo_lang::Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source);
    // Nothing is connected, which the compiler may complain about.
    let d = nihilo_lang::compile(&project).design.expect("the parts are known");
    let mut examined = 0;
    for (i, angle) in [0.0, 90.0, 180.0, 270.0, 37.0, 359.9996].into_iter().enumerate() {
        let placements = d.real_parts().enumerate().map(|(n, (part, _))| Placement {
            part,
            x_mm: 10.0 + (n % 5) as f64 * 20.0,
            y_mm: 10.0 + (n / 5) as f64 * 20.0,
            rot_deg: angle,
            face: Face::ALL[(n + i) % 2],
        });
        let l = Layout { placements: placements.collect(), ..Layout::default() };
        let all = lists(&d, &l);
        check_lists(&d, &l, &all);
        examined += check_directions(&d, &l, &all);
    }
    assert_eq!(examined, 6 * 13);
}

/// Maker, number and price of a part changed by hand.
fn changed(mut d: Design, refdes: &str, change: impl FnOnce(&mut Sourcing)) -> Design {
    change(&mut d.parts.iter_mut().find(|p| p.refdes == refdes).expect("the part is there").source);
    d
}

/// Four parts next to each other.
fn row_of_four() -> (Design, Layout) {
    let source = "use transistor/ao3400a\n use display/oled-096\n device Four { net V5 5V\n net GND ground\n \
                  V5 -- r: Res(1k) -- GND\n V5 -- c: Cap(100nF) -- GND\n q: Ao3400a\n q.S -- GND\n q.G -- GND\n q.D -- V5\n \
                  oled: Oled096\n board { size 80mm x 40mm }\n limits { quantity 30 } }";
    let mut project = nihilo_lang::Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let d = nihilo_lang::compile(&project).design.expect("the parts are known");
    let placements = d.real_parts().enumerate().map(|(i, (part, _))| Placement {
        part,
        x_mm: 5.0 + 10.0 * i as f64,
        y_mm: 20.0,
        rot_deg: 0.0,
        face: Face::Top,
    });
    let l = Layout { placements: placements.collect(), ..Layout::default() };
    (d, l)
}

/// Who fits a part, and how many of it are bought.
fn bought(all: &Lists, refdes: &str) -> Vec<(String, u32)> {
    let has = |r: &&Vec<String>| r[1].split(',').any(|x| x == refdes);
    all.purchase.iter().filter(has).map(|r| (r[0].clone(), r[5].parse().unwrap())).collect()
}

#[test]
fn what_the_assembler_does_not_get() {
    let (d, l) = row_of_four();
    let names = |all: &Lists| {
        let bom: BTreeSet<String> = all.bom.iter().flat_map(|r| r[1].split(',')).map(String::from).collect();
        let cpl: BTreeSet<String> = all.cpl.iter().map(|r| r[0].clone()).collect();
        assert_eq!(bom, cpl);
        bom.into_iter().collect::<Vec<_>>().join(" ")
    };
    let all = lists(&d, &l);
    assert_eq!(names(&all), "C1 Q1 R1");
    let you = |all: &Lists, refdes: &str| assert!(matches!(&bought(all, refdes)[..], [(who, n)] if who == "you" && *n >= 30), "{refdes}");
    you(&all, "U1");
    // Four pins to solder the display with.
    you(&all, "U1-1");
    assert!(matches!(&bought(&all, "Q1")[..], [(who, 30)] if who == "assembler"));

    // By hand, without a number, without an angle: always the same, it is left to you.
    for change in [|s: &mut Sourcing| s.by_hand = true, |s: &mut Sourcing| s.lcsc = None, |s: &mut Sourcing| s.cpl = None] {
        let d = changed(d.clone(), "Q1", change);
        let all = lists(&d, &l);
        assert_eq!(names(&all), "C1 R1");
        you(&all, "Q1");
    }
    // Without a maker's number either, there is still a line that says what it is.
    let d = changed(d, "Q1", |s| *s = Sourcing::default());
    let all = lists(&d, &l);
    let row = all.purchase.iter().find(|r| r[1] == "Q1").unwrap();
    assert_eq!(row[4..8], ["1", "30", "", ""].map(String::from));
    assert!(row[3].contains("AO3400A"), "{row:?}");
}

/// The assembler and a person buy for themselves, even if it is the same thing.
#[test]
fn two_buyers() {
    let (d, l) = sentinel_board();
    let all = lists(d, l);
    let (placed, by_hand) = (bought(&all, "J1"), bought(&all, "U3-1"));
    assert_eq!((placed[0].0.as_str(), by_hand[0].0.as_str()), ("assembler", "you"));
    assert_eq!((placed[0].1, by_hand[0].1), (100, 100));
    let once: Vec<&str> = all.purchase.iter().flat_map(|r| r[1].split(',')).filter(|r| !r.is_empty()).collect();
    assert_eq!(once.len(), once.iter().collect::<BTreeSet<_>>().len());
    // Prices fall with the quantity that one of them buys, so the cost of the parts keeps them apart as well.
    let together = d.bom(100).into_iter().find(|l| l.refdes.iter().any(|r| r == "J1")).unwrap();
    assert_eq!(together.refdes, ["J1"]);
}

/// Quantities, prices and sums, and that everything that has to be bought is there.
#[test]
fn purchase_adds_up() {
    for (d, l) in [sentinel_board(), lantern_board()] {
        let all = lists(d, l);
        let devices = d.limits.quantity;
        let mut sum = 0.0;
        let mut names = BTreeSet::new();
        for row in &all.purchase {
            let (count, buy) = (number(&row[4]), number(&row[5]));
            assert!(buy >= count * f64::from(devices), "{row:?}");
            assert!((buy * number(&row[6]) - number(&row[7])).abs() < 1e-6, "{row:?}");
            names.extend(row[1].split(',').map(String::from));
            if row[1].is_empty() {
                assert!(row[2] == "M2.5" && count == 4.0 && d.enclosure.is_some(), "{row:?}");
            } else {
                sum += number(&row[7]);
            }
        }
        for (id, p) in d.real_parts() {
            assert_eq!(names.contains(&p.refdes), d.def(id).class != PartClass::TestPoint, "{}", p.refdes);
        }
        let cost = nihilo_fab::cost(d, l, &nihilo_fab::Bodies::default(), devices);
        assert!((cost.parts_usd * f64::from(devices) - sum).abs() < 1e-6, "{} {sum}", cost.parts_usd);
    }
}

/// The three lamps lie in a drawer: the assembler does not hear of them, the sum lacks them and says so, and
/// the sheet has them in a list of their own.
#[test]
fn what_is_there_already() {
    let (plain, l) = lantern_board();
    let mut d = plain.clone();
    let lamps: Vec<PartId> = d.real_parts().filter(|(_, p)| p.source.mpn.starts_with("WS2812B")).map(|(id, _)| id).collect();
    assert_eq!(lamps.len(), 3);
    for id in &lamps {
        (d.parts[*id].source.owned, d.parts[*id].source.by_hand) = (true, true);
    }
    let names: Vec<&str> = lamps.iter().map(|id| d.parts[*id].refdes.as_str()).collect();
    let all = lists(&d, l);
    for r in &names {
        assert_eq!(bought(&all, r), [("you, who have it".into(), 0)]);
        assert!(!all.cpl.iter().any(|row| row[0] == *r), "{r}");
    }
    let [with, without] = [plain, &d].map(|d| nihilo_fab::cost(d, l, &nihilo_fab::Bodies::default(), 5));
    // Five pieces are the smallest order, 15 are needed.
    let lamp = 0.0862 * 3.0;
    assert!((with.parts_usd - without.parts_usd - lamp).abs() < 1e-9, "{} {}", with.parts_usd, without.parts_usd);
    let said = without.extras.iter().find(|x| x.what == nihilo_fab::OWNED).unwrap();
    assert_eq!((said.usd, said.basis.as_str()), (0.0, format!("not in the sum, worth 0.26 USD a device: {}", names.join(", ")).as_str()));
    assert!(!with.extras.iter().any(|x| x.what == nihilo_fab::OWNED));
    let sheet = nihilo_fab::order_sheet(&d, l, 5);
    let (_, after) = sheet.split_once("## What you have already").unwrap();
    let (own, rest) = after.split_once("\n## ").unwrap();
    assert!(own.contains(&names.join(", ")) && own.contains("| 15 |"), "{own}");
    assert!(rest.contains(&format!("**{}**", names[0])), "how it is soldered: {rest}");
    assert!(!nihilo_fab::order_sheet(plain, l, 5).contains("have already"));
}

#[test]
fn long_rows_are_split() {
    let mut source = String::from("device Many {\n net V5 5V\n net GND ground\n board { size 100mm x 100mm }\n");
    source.extend((0..450).map(|i| format!("V5 -- r{i}: Res(1k) -- GND\n")));
    let d = compile(&(source + "}"));
    let placements = d.real_parts().enumerate().map(|(i, (part, _))| Placement {
        part,
        x_mm: 3.0 + (i % 25) as f64 * 3.5,
        y_mm: 3.0 + (i / 25) as f64 * 3.5,
        rot_deg: 0.0,
        face: Face::Top,
    });
    let l = Layout { placements: placements.collect(), ..Layout::default() };
    let all = lists(&d, &l);
    check_lists(&d, &l, &all);
    let counts: Vec<usize> = all.bom.iter().map(|r| r[1].split(',').count()).collect();
    assert_eq!(counts, [200, 200, 50]);
}

/// What alone is reason enough to put a cell in quotes, and what is not.
#[test]
fn quotes() {
    let (d, l) = row_of_four();
    for (mpn, cell) in [("AO3400A", "AO3400A"), ("AO \"34\"", "\"AO \"\"34\"\"\""), ("AO,34", "\"AO,34\""), ("AO 34 ", "\"AO 34 \"")] {
        let d = changed(d.clone(), "Q1", |s| s.mpn = mpn.into());
        let files: BTreeMap<String, Vec<u8>> = nihilo_fab::factory_files(&d, &l).into_iter().collect();
        let text = std::str::from_utf8(&files[&format!("{}-bom.csv", nihilo_fab::file_name(&d))]).unwrap();
        assert!(text.lines().any(|line| line.starts_with(&format!("{cell},Q1,"))), "{mpn}: {text}");
    }
}

/// Everything a name can contain, read back by a second program.
#[test]
fn awkward_names() {
    const MPN: &str = "AO \"34\",00; 5%\n温度 µΩ";
    let (d, l) = row_of_four();
    let mut d = changed(d, "Q1", |s| {
        s.mpn = MPN.into();
        s.maker = " Ünique, \"Parts\" ".into();
    });
    d.name = "温度 sensor / v2".into();
    assert_eq!(nihilo_fab::file_name(&d), "sensor-v2");
    // On one line, because not every program knows that a cell may have several.
    let clean = MPN.replace('\n', " ");
    let all = lists(&d, &l);
    assert!(all.bom.iter().any(|r| r[0] == clean && r[1] == "Q1"), "{:?}", all.bom);
    let row = all.purchase.iter().find(|r| r[1] == "Q1").unwrap();
    assert_eq!((&row[9], &row[10]), (&" Ünique, \"Parts\" ".to_string(), &clean));

    let dir = scratch("awkward_names");
    write(&dir, &d, &l);
    let Some(text) = python("table.py", &[&dir.join("sensor-v2-bom.csv"), &dir.join("purchase.csv")]) else {
        return eprintln!("Python is not installed, so only this test's own reader has read the lists");
    };
    let read: Vec<Rows> = serde_json::from_str(&text).unwrap();
    assert_eq!((&read[0][1..], &read[1][1..]), (&all.bom[..], &all.purchase[..]));
}

#[test]
fn names_of_files() {
    let name = |s: &str| nihilo_fab::file_name(&Design { name: s.into(), ..bare(20.0, 20.0, 0.0) });
    assert_eq!(name("sentinel"), "sentinel");
    assert_eq!(name("My Board_v1.2"), "My-Board_v1.2");
    assert_eq!(name("温度计"), "board");
    assert_eq!(name(""), "board");
    assert_eq!(name("../../etc/passwd"), "etc-passwd");
    assert_eq!(name("a / b"), "a-b");
}

/// The archive holds the board files and nothing else, and opens everywhere.
#[test]
fn archive() {
    let (d, l) = lantern_board();
    let files = nihilo_fab::factory_files(d, l);
    let names: BTreeSet<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    let board = ["GTL", "GBL", "GTS", "GBS", "GTO", "GBO", "GTP", "GBP", "GKO"].map(|k| format!("lantern.{k}"));
    let board: BTreeSet<String> = board.into_iter().chain(["lantern-PTH.drl".into(), "lantern-NPTH.drl".into()]).collect();
    let mut want: BTreeSet<String> = board.iter().map(|n| format!("gerber/{n}")).collect();
    want.extend(["lantern-gerber.zip", "lantern-bom.csv", "lantern-cpl.csv", "purchase.csv"].map(String::from));
    assert_eq!(names, want.iter().map(String::as_str).collect());
    assert!(files == nihilo_fab::factory_files(d, l), "two runs differ");
    for (name, data) in files.iter().filter(|(n, _)| n.starts_with("gerber/")) {
        assert!(!std::str::from_utf8(data).unwrap().contains("Date"), "{name} says when it was made");
    }

    let dir = scratch("archive");
    write(&dir, d, l);
    match std::process::Command::new("unzip").arg("-tq").arg(dir.join("lantern-gerber.zip")).output() {
        Ok(out) => assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout)),
        Err(_) => eprintln!("unzip is not installed"),
    }
    let Some(text) = python("archive.py", &[&dir.join("lantern-gerber.zip"), &dir.join("gerber")]) else {
        return eprintln!("Python is not installed, so it did not read the archive");
    };
    assert_eq!(serde_json::from_str::<BTreeSet<String>>(&text).unwrap(), board);
}
