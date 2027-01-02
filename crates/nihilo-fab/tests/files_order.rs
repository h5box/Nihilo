//! `order.md`, read as a person reads it: every number and every direction in it is
//! compared with the board, the lists and the cost.

mod files;

use files::*;
use nihilo_fab::{Beside, Bodies, OwnSolid, cost, order_sheet, order_sheet_with};
use nihilo_ir::*;
use nihilo_lang::Project;
use std::collections::BTreeMap;

/// The sheet, cut into its headings and the tables below them.
struct Read {
    text: String,
    sections: Vec<(String, String)>,
}

impl Read {
    fn new(text: String) -> Read {
        let mut sections: Vec<(String, String)> = Vec::new();
        for line in text.lines() {
            match line.strip_prefix("# ").or(line.strip_prefix("## ")) {
                Some(title) => sections.push((title.into(), String::new())),
                None => {
                    let body = &mut sections.last_mut().expect("the sheet begins with a title").1;
                    *body += line;
                    body.push('\n');
                }
            }
        }
        let read = Read { text, sections };
        read.check_form();
        read
    }
    /// The steps count up, tables have as many cells in every row, links lead somewhere.
    fn check_form(&self) {
        let steps: Vec<&str> = self.sections.iter().filter_map(|(t, _)| t.split_once(". ").map(|(n, _)| n)).collect();
        let want: Vec<String> = (1..=steps.len()).map(|n| n.to_string()).collect();
        assert_eq!(steps, want);
        assert!(steps.len() >= 5);
        for (title, body) in &self.sections {
            assert!(!body.trim().is_empty(), "nothing below {title}");
            for table in tables(body) {
                assert!(table.len() > 1 && table.iter().all(|r| r.len() == table[0].len()), "{title}: {table:?}");
            }
        }
        for link in self.text.split("](#").skip(1).map(|t| t.split(')').next().unwrap()) {
            let anchor = |t: &str| t.to_lowercase().replace(' ', "-");
            assert!(self.sections.iter().any(|(t, _)| anchor(t) == link), "#{link} leads nowhere");
        }
        assert!(self.text.lines().all(|l| l.starts_with('|') || l.chars().count() <= 100), "a long line");
        assert!(!self.text.contains("\n\n\n") && self.text.ends_with('\n') && !self.text.ends_with("\n\n"));
    }
    fn section(&self, title: &str) -> &str {
        let found = self.sections.iter().find(|(t, _)| t.ends_with(title));
        &found.unwrap_or_else(|| panic!("no section {title}")).1
    }
    fn has(&self, title: &str) -> bool {
        self.sections.iter().any(|(t, _)| t.ends_with(title))
    }
    /// The text on one line, as a reader sees it.
    fn flat(&self, title: &str) -> String {
        self.section(title).split_whitespace().collect::<Vec<_>>().join(" ")
    }
    /// The value next to a field.
    fn choice(&self, title: &str, field: &str) -> String {
        let all = tables(self.section(title));
        let row = all.iter().flatten().find(|r| r[0] == field).unwrap_or_else(|| panic!("no field {field}"));
        row[1].clone()
    }
}

/// Rows of all tables; the second line of each, dashes, is left out.
fn tables(body: &str) -> Vec<Vec<Vec<String>>> {
    let mut out: Vec<Vec<Vec<String>>> = Vec::new();
    let mut inside = false;
    for line in body.lines() {
        let Some(row) = line.strip_prefix("| ").and_then(|l| l.strip_suffix(" |")) else {
            inside &= line.starts_with("|---");
            continue;
        };
        if !inside {
            out.push(Vec::new());
        }
        inside = true;
        let cells = row.replace("\\|", "\u{1}");
        out.last_mut().unwrap().push(cells.split(" | ").map(|c| c.replace('\u{1}', "|")).collect());
    }
    out
}

fn placement(d: &Design, l: &Layout) -> BTreeMap<String, Vec<String>> {
    let text = nihilo_fab::factory_files(d, l).into_iter().find(|(n, _)| n.ends_with("-cpl.csv")).unwrap().1;
    let text = String::from_utf8(text).unwrap();
    text.lines().skip(1).map(|l| l.split(',').map(String::from).collect::<Vec<_>>()).map(|r| (r[0].clone(), r)).collect()
}

/// Where a phrase of the sheet points to.
fn direction(phrase: &str) -> (f64, f64) {
    let words = [
        ("at the upper left", (-1.0, 1.0)),
        ("at the upper right", (1.0, 1.0)),
        ("at the lower left", (-1.0, -1.0)),
        ("at the lower right", (1.0, -1.0)),
        ("on the left", (-1.0, 0.0)),
        ("on the right", (1.0, 0.0)),
        ("at the top", (0.0, 1.0)),
        ("at the bottom", (0.0, -1.0)),
        ("looks to the left", (-1.0, 0.0)),
        ("looks to the right", (1.0, 0.0)),
        ("looks up", (0.0, 1.0)),
        ("looks down", (0.0, -1.0)),
    ];
    words.iter().find(|(w, _)| phrase.contains(w)).unwrap_or_else(|| panic!("no direction in {phrase}")).1
}

/// Every part with a direction is in one of the tables, at the place and the angle of the
/// list, and its mark is where the words say.
fn check_placement(d: &Design, l: &Layout, sheet: &Read) {
    let listed = placement(d, l);
    let body = sheet.section("Compare the placement");
    let mut told: Vec<&str> = Vec::new();
    let all = tables(body);
    for row in all.iter().flat_map(|t| &t[1..]) {
        let [refdes, _, at, angle, look] = &row[..] else { panic!("{row:?}") };
        let own = &listed[refdes];
        let near = |a: &str, b: &str| (a.parse::<f64>().unwrap() - b.parse::<f64>().unwrap()).abs() < 0.0051;
        let (x, y) = at.trim_end_matches(", solder side").split_once(", ").unwrap();
        assert!(near(x, &own[1]) && near(y, &own[2]) && angle == &own[4], "{row:?}: {own:?}");
        assert_eq!(at.ends_with("solder side"), own[3] == "B");
        told.push(refdes);

        let id = d.parts.iter().position(|p| &p.refdes == refdes).unwrap();
        let (f, p) = (d.footprint(id), l.placement(id).unwrap());
        let (from, to) = match (&f.edge, f.pin1_mark) {
            // Its opening is on the side away from the middle of the board.
            (Some(_), _) => ((d.board.width_mm / 2.0, d.board.height_mm / 2.0), p.apply((0.0, 0.0))),
            (None, Some(_)) => (p.apply((0.0, 0.0)), p.apply((f.pads[0].x, f.pads[0].y))),
            (None, None) => {
                assert!(look.contains("no dot is printed"), "{look}");
                continue;
            }
        };
        let seen = (if p.face == Face::Bottom { from.0 - to.0 } else { to.0 - from.0 }, to.1 - from.1);
        let said = direction(look);
        let cos = (seen.0 * said.0 + seen.1 * said.1) / seen.0.hypot(seen.1) / said.0.hypot(said.1);
        assert!(cos > 0.8, "{refdes}: {look}, but it is towards {seen:?}");
    }
    let plain = sheet.flat("Compare the placement");
    let plain = plain.split("lie along their two pads: ").nth(1).map_or(String::new(), |t| t.split('.').next().unwrap().to_string());
    told.extend(plain.split(", ").filter(|r| !r.is_empty()));
    told.sort_unstable();
    assert_eq!(told, listed.keys().map(String::as_str).collect::<Vec<_>>());
}

fn usd(cell: &str) -> f64 {
    cell.parse().unwrap_or_else(|_| panic!("{cell} is no price"))
}

/// What no computation knows and whoever orders and builds it has to, word for word and before anything is ordered.
#[test]
fn what_the_designer_says() {
    let (d, l) = sentinel_board();
    assert!(!order_sheet(d, l, 5).contains(nihilo_fab::NOTES));
    let told = |words: &str| {
        let mut project = Project::detached();
        project.overlay.insert("hw/main.nhl".into(), format!("device Two {{\n{words}\nnet GND ground\nboard {{ size 30mm x 30mm }}\n}}"));
        nihilo_lang::compile(&project)
    };
    let screws = "The four screws press the board onto the plate, which cools it.";
    let source = format!("note \"{screws}\"\nnote \"One dead contact of the relay halves the brake.\"");
    let c = told(&source);
    let says = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0)).says;
    assert_eq!(says, [screws, "One dead contact of the relay halves the brake."]);
    let s = Read::new(order_sheet(&Design { says, ..d.clone() }, l, 5));
    let section = s.flat(nihilo_fab::NOTES);
    assert!(section.contains(screws) && section.contains("One dead contact of the relay halves the brake."), "{section}");
    assert!(s.text.find(nihilo_fab::NOTES) < s.text.find("Upload the board"));
    assert!(told("note \" \"").diags.0.iter().any(|x| x.code == "E021" && x.help.as_ref().unwrap().contains("note")));
}

#[test]
fn five_of_the_example() {
    let (d, l) = sentinel_board();
    let s = Read::new(order_sheet(d, l, 5));
    assert!(!s.text.contains("order 5 first"), "five is where one begins");

    let board = |field: &str| s.choice("Choose the board", field);
    assert_eq!(board("Layers"), "2");
    assert_eq!(board("Dimensions"), "50 x 38 mm");
    assert_eq!(board("PCB Qty"), "5");
    assert_eq!(board("PCB Thickness"), "1.6 mm");
    assert_eq!(board("PCB Color"), "Green");
    assert_eq!(board("Silkscreen"), "White");
    assert!(board("Surface Finish").contains("LeadFree HASL"));
    assert_eq!(board("Outer Copper Weight"), "1 oz");
    assert_eq!(board("Min via hole size/diameter"), "0.3 mm / (0.4/0.45 mm)");
    // The contacts of the USB socket are 0.2 mm apart. What is left beside the holes for its plastic pegs holds no solder back.
    let web = s.flat("Choose the board");
    assert!(web.contains("Leave the remark for the board (*PCB Remark*) empty"), "{web}");
    // With 0.05 mm of margin on both sides half of that is left.
    let mut wide = d.clone();
    wide.board.rules.mask_margin_mm = 0.05;
    let web = Read::new(order_sheet(&wide, l, 5)).flat("Choose the board");
    assert!(web.contains("between pads of J2 is only 0.10 mm") && web.contains("Solder mask bridge is required."), "{web}");

    let assembly = |field: &str| s.choice("Switch on the assembly", field);
    assert_eq!(assembly("type of assembly"), "**Economic**");
    assert_eq!(assembly("side"), "Top Side");
    assert_eq!(assembly("how many boards get parts"), "5");
    assert!(assembly("*Confirm Parts Placement*").starts_with("**Yes**"));

    let parts = &tables(s.section("Compare the parts"))[0];
    assert!(s.flat("Compare the parts").contains("**23 rows, every one ticked**") && parts.len() == 24);
    assert!(parts.contains(&["C14663", "100nF", "4", "C2, C3, C4, C5"].map(String::from).to_vec()));
    assert!(s.flat("Compare the parts").contains("Missing on purpose: U3 (fitted by hand)."));

    // One part that is not in stock stops the whole order, and a program runs on one chip only.
    let stock = s.flat("Compare the parts");
    assert!(stock.contains("look at the stock of every row") && stock.contains("5 boards are to get parts"), "{stock}");
    assert!(stock.contains("No substitute for U2 (`C5187096`)"), "{stock}");

    check_placement(d, l, &s);
    let look = |refdes: &str| {
        let all = tables(s.section("Compare the placement"));
        let table = all.iter().position(|t| t.iter().any(|r| r[0] == refdes)).unwrap();
        (table, all[table].iter().find(|r| r[0] == refdes).unwrap()[4].clone())
    };
    // First those that nobody has seen, last those that were right.
    for (refdes, table) in [("BZ1", 0), ("J1", 0), ("U1", 0), ("U2", 1), ("Q1", 1), ("D1", 2), ("J2", 2), ("U4", 2)] {
        assert_eq!(look(refdes).0, table, "{refdes}");
    }
    assert!(look("J2").1.contains("looks down, over the edge"));
    assert!(look("D1").1.contains("the cathode"));

    let open = s.flat("What nobody has verified");
    for word in ["The prices.", "slots of J2", "angles of BZ1, J1, U1", "in stock", "length of the screws", "X-ray pictures of U1"] {
        assert!(open.contains(word), "{word} is missing in {open}");
    }
    let own = s.flat("What you buy and solder yourself");
    for word in [
        "C5248080",
        "C2691448",
        "**U3**",
        "Solder its 4 pins from the solder side",
        "4 screws",
        "It needs 1 x pin header",
        "Its lowest point is 1.5 mm above the board",
        "The short ends of the pin header",
    ] {
        assert!(own.contains(word), "{word} is missing in {own}");
    }
    // Its leads end 4.1 mm below the upper face of a board of 1.6 mm.
    assert!(own.contains("No more than 2.5 mm may stand out there"), "{own}");
    // The module rests on its pin header, whose plastic is higher than that.
    assert!(!own.contains("stands 1.5 mm"), "{own}");
    let with = Read::new(order_sheet_with(d, l, 5, &Beside { screw_mm: Some(10.0), jig: true, ..Beside::default() }));
    assert!(with.flat("What you buy and solder yourself").contains("M2.5 x 10 mm"));
    assert!(!with.flat("What nobody has verified").contains("length of the screws"));
    assert!(with.text.contains("`test/jig.md`") && !s.text.contains("jig.md"));
    let early = order_sheet_with(d, l, 5, &Beside { untested: true, ..Beside::default() });
    assert!(s.text.contains("test/test.py") && !early.contains("test/test.py") && early.contains("not worked out yet"), "{early}");
    let unfound = vec!["Leads that are not soldered: 12 possible mistakes. Look at U1.".into()];
    let told = Read::new(order_sheet_with(d, l, 5, &Beside { unfound, ..Beside::default() }));
    assert!(told.flat("When the boards arrive").contains("12 possible mistakes") && !s.text.contains("can still have a mistake"));
    let untried = vec!["`q1 short` after or beside `buck.SW open`: too slow".into()];
    let told = Read::new(order_sheet_with(d, l, 5, &Beside { untried, ..Beside::default() }));
    assert!(told.flat("Broken parts that nobody has judged").contains("`buck.SW open`") && !s.text.contains("nobody has judged"));
    assert!(own.contains("the lid turned over, what presses a button"), "{own}");
    assert_eq!(order_sheet(d, l, 5), s.text, "two runs differ");
    let solid = |name: &str, count, bought: bool| OwnSolid {
        exact: true,
        name: name.into(),
        how: "printed, PLA".into(),
        count,
        cm3: 1.0,
        material: "PLA".into(),
        printed: !bought,
        bought,
    };
    let solids = vec![solid("Foot", 4, false), solid("Bearing", 1, true)];
    let sheet = Read::new(order_sheet_with(d, l, 5, &Beside { solids, case: vec!["base".into()], ..Beside::default() }));
    let more = sheet.flat("What else belongs to it");
    assert!(more.contains("| Foot | printed, PLA | 20 | `mechanics/solids/Foot.stl`") && more.contains("it is bought"), "{more}");
    assert!(more.contains("`mechanics/base.stl`") && more.contains("only its plastic is known: ask"), "{more}");
    assert!(sheet.text.contains("| around the board | base, Foot, Bearing, see"), "{}", sheet.text);
    assert!(sheet.text.contains("USD a device, without what goes around the board, shipping"), "{}", sheet.text);
    assert!(!s.text.contains("mechanics/solids"));
}

/// Who buys from the list needs to know how long the screws are, as who reads the sheet does.
#[test]
fn screws_have_a_length() {
    let (d, l) = sentinel_board();
    let list = |screw_mm: Option<f64>| {
        let files = nihilo_fab::factory_files_with(d, l, &Beside { screw_mm, ..Beside::default() });
        String::from_utf8(files.into_iter().find(|(name, _)| name == "purchase.csv").unwrap().1).unwrap()
    };
    let known = list(Some(12.0));
    let screws: Vec<&str> = known.lines().filter(|line| line.contains("screw")).collect();
    assert!(matches!(&screws[..], [one] if one.starts_with("you,,M2.5 x 12 mm,") && one.contains(",4,")), "{screws:?}");
    assert_eq!(known.replace("M2.5 x 12 mm", "M2.5"), list(None), "nothing else differs");
}

/// Everything that is copied from the tables to the page, for a board that has little in
/// common with the usual one, and more bare boards than get parts.
/// The factory's table of boards for the Economic service has columns for layers, thickness, colour, finish and number, and none for copper
/// (https://jlcpcb.com/capabilities/pcb-assembly-capabilities, read on 2 January 2027). Whoever orders 2 oz hears that, and what the other
/// service costs: the same as where a part wants that service.
#[test]
fn thick_copper_in_the_economic_service() {
    let (d, l) = sentinel_board();
    let sheet = |um: f64, standard: bool| {
        let mut d = d.clone();
        d.board.copper_um = um;
        d.parts.iter_mut().find(|p| p.refdes == "U1").unwrap().source.standard_only = standard;
        Read::new(order_sheet(&d, l, 5))
    };
    let (title, open) = ("Switch on the assembly", "What nobody has verified");
    let total = |s: &Read| -> f64 {
        let row = s.text.lines().rfind(|l| l.starts_with("| **together**"));
        row.unwrap().split('|').nth(2).unwrap().trim().parse().unwrap()
    };
    let thick = sheet(70.0, false);
    assert_eq!(thick.choice(title, "type of assembly"), "**Economic**");
    let more = format!("{:.2} USD more", total(&sheet(70.0, true)) - total(&thick));
    let said = thick.flat(title);
    for words in ["copper of 70 um (2 oz)", "does not say whether", "does not let you choose Economic, take Standard", &more] {
        assert!(said.contains(words), "{words}: {said}");
    }
    let said = thick.flat(open);
    assert!(said.contains("Whether the Economic service takes boards with copper of 70 um") && said.contains(&more), "{more}: {said}");
    // Nothing to say of 1 oz, which everybody orders, nor where it is the Standard service anyway, which has no limit.
    for s in [sheet(35.0, false), sheet(70.0, true)] {
        assert!(!s.flat(title).contains("does not say whether") && !s.flat(open).contains("Whether the Economic"), "{}", s.text);
    }
}

/// "When both Economic PCBA and Standard PCBA are available for the same order, the total price difference between the two options must be at least
/// $14.93. If the difference is less than $14.93, the shortfall is charged as a handling fee." (https://jlcpcb.com/help/article/pcb-assembly-price,
/// read on 2 January 2027.) The Standard service takes half as much for a part number that is not Basic, so with many of them it is hardly dearer.
#[test]
fn the_standard_service_is_never_nearly_as_cheap() {
    let (d, l) = sentinel_board();
    // So many part numbers that are not Basic, each of its own; all others are.
    let sheet = |dear: usize, standard: bool| {
        let mut d = d.clone();
        d.board.copper_um = 70.0;
        for (i, p) in d.parts.iter_mut().filter(|p| p.source.lcsc.is_some()).enumerate() {
            p.source.basic = i >= dear;
            p.source.lcsc = Some(format!("C{}", 9_000_000 + if i < dear { i } else { dear }));
        }
        d.parts.iter_mut().find(|p| p.refdes == "U1").unwrap().source.standard_only = standard;
        Read::new(order_sheet(&d, l, 5))
    };
    let total = |s: &Read| -> f64 {
        let row = s.text.lines().rfind(|l| l.starts_with("| **together**"));
        row.unwrap().split('|').nth(2).unwrap().trim().parse().unwrap()
    };
    let mut seen = [0; 3];
    for dear in 0..40 {
        let (economic, standard) = (sheet(dear, false), sheet(dear, true));
        // Where there is no choice the page names no fee, and the bill has none.
        assert!(!standard.text.contains("14.93") && !standard.text.contains("handling"), "{dear}");
        let apart = total(&standard) - total(&economic);
        let least = "14.93 USD more for this order if the page offers both services, the least that the factory takes between them, and";
        let (kind, want) = match apart {
            14.93.. => (0, format!("{apart:.2} USD more for this order")),
            0.0.. => (1, format!("{least} {apart:.2} USD more if it offers only that one")),
            _ => (2, format!("{least} {:.2} USD less if it offers only that one", -apart)),
        };
        seen[kind] += 1;
        for title in ["Switch on the assembly", "What nobody has verified"] {
            let said = economic.flat(title);
            assert!(said.contains(&want) && said.contains("14.93") == (kind > 0), "{dear}: {want}, not: {said}");
        }
    }
    assert!(seen.iter().all(|n| *n > 1), "{seen:?}");
}

#[test]
fn every_field() {
    let (d, l) = sentinel_board();
    let mut d = d.clone();
    let b = &mut d.board;
    (b.color, b.finish, b.thickness_mm, b.copper_um) = ("white".into(), Finish::Enig, 1.2, 70.0);
    (b.rules.via_drill_mm, b.rules.via_mm) = (0.2, 0.4);
    let s = Read::new(order_sheet(&d, l, 2));
    let check = |title: &str, want: &[(&str, &str)]| {
        let rows = tables(s.section(title)).remove(0);
        let have: Vec<(&str, &str)> = rows[1..].iter().map(|r| (r[0].as_str(), r[1].as_str())).collect();
        assert_eq!(have, want, "{title}");
    };
    check(
        "Upload the board",
        &[
            ("component side", "the words \"GND\", \"TX\", \"RX\" can be read, they are not mirrored"),
            ("solder side", "the test points TP1, TP2, TP3, TP4, TP5, TP6, TP7, TP8 are blank metal, not covered"),
            ("solder side", "round spots of blank metal without a part, for the contacts of the test: 8"),
            ("holes for screws", "4 of 2.7 mm"),
            ("slots", "4 at J2"),
            ("outline", "one closed line, corners rounded with 3 mm"),
        ],
    );
    check(
        "Choose the board",
        &[
            ("Base Material", "FR-4"),
            ("Layers", "2"),
            ("Dimensions", "50 x 38 mm"),
            ("PCB Qty", "5"),
            ("Different Design", "1"),
            ("Delivery Format", "Single PCB"),
            ("PCB Thickness", "1.2 mm"),
            ("PCB Color", "White"),
            ("Silkscreen", "Black"),
            ("Material Type", "FR4 TG135"),
            ("Surface Finish", "**ENIG**. The page comes with OSP, which is wrong here"),
            ("Outer Copper Weight", "2 oz"),
            ("Via Covering", "Tented"),
            ("Min via hole size/diameter", "the one for holes of 0.2 mm in 0.4 mm; it costs extra"),
            ("Mark on PCB", "Remove Mark"),
            ("Electrical Test", "Flying Probe Fully Test"),
        ],
    );
    check(
        "Switch on the assembly",
        &[
            ("type of assembly", "**Standard**"),
            ("side", "Top Side"),
            ("how many boards get parts", "2"),
            ("edge rails and fiducials", "added by the factory"),
            ("*Confirm Parts Placement*", "**Yes**. You see the final placement before anything is soldered. It costs 0.45 USD"),
        ],
    );
    let in_short = &tables(s.section("How to order sentinel 0.1.0"))[0];
    assert_eq!(in_short[1][1], "5 of 50 x 38 mm, for 2 devices");
    assert_eq!(in_short[2][1], "32 on each board, of 23 kinds, on the component side");
    assert!(s.flat("When the boards arrive").contains("Sometimes fewer than the 2 come with parts on"));
    assert!(s.flat("When the boards arrive").contains("3 bare boards are left over"));

    // Note 3 of the factory's page of capabilities.
    for (hole, pad, extra) in
        [(0.3, 0.4, None), (0.25, 0.45, Some(false)), (0.25, 0.4, Some(true)), (0.2, 0.45, Some(false)), (0.15, 0.5, Some(true))]
    {
        (d.board.rules.via_drill_mm, d.board.rules.via_mm) = (hole, pad);
        for layers in [2, 4] {
            d.board.layers = layers;
            let s = Read::new(order_sheet(&d, l, 2));
            let choice = s.choice("Choose the board", "Min via hole size/diameter");
            let told = (!choice.starts_with("0.3 mm /")).then(|| choice.ends_with("it costs extra"));
            assert_eq!(told, extra, "{hole} in {pad}: {choice}");
        }
    }
    d.board.layers = 2;

    d.board.finish = Finish::LeadedHasl;
    let s = Read::new(order_sheet(&d, l, 2));
    assert!(s.choice("Choose the board", "Surface Finish").starts_with("**HASL (with lead)**."));
    assert!(s.flat("When the boards arrive").contains("There is lead in the solder."));
}

/// Words are looked for on the side where they are printed.
#[test]
fn words_on_both_sides() {
    let d = compile(
        r#"
        use passive
        device Two {
            net V3 3.3V
            net GND ground
            V3 -- r1: Res(1k) -- GND
            V3 -- r2: Res(1k) -- GND
            board { size 20mm x 20mm; place r1 at 6mm 10mm; place r2 at 14mm 10mm; place r2 bottom; text "TOP" near r1; text "BOT" near r2 }
        }"#,
    );
    let l = board(&d, 1, &[0.0]);
    let s = Read::new(order_sheet(&d, &l, 5));
    let rows = tables(s.section("Upload the board")).remove(0);
    let words = |side: &str| rows.iter().filter(|r| r[0] == side && r[1].contains("the words")).map(|r| r[1].clone()).collect::<Vec<_>>();
    assert_eq!(words("component side"), ["the words \"TOP\" can be read, they are not mirrored"]);
    assert_eq!(words("solder side"), ["the words \"BOT\" can be read, they are not mirrored"]);
}

/// What is different for boards with layers inside.
#[test]
fn fields_of_four_layers() {
    let (mut d, l) = pressed(&sentinel_board().0, &sentinel_board().1, 4);
    let s = Read::new(order_sheet(&d, &l, 5));
    assert!(s.flat("Upload the board").contains("must come to **4 layers** and"));
    assert_eq!(s.choice("Upload the board", "order of the copper"), "`.GTL`, `.G1`, `.G2`, `.GBL`, from the top down");
    assert_eq!(s.choice("Choose the board", "Layers"), "4");
    assert_eq!(s.choice("Choose the board", "Inner Copper Weight"), "0.5 oz");
    let asked = |s: &Read| s.choice("Choose the board", "Stack-up, or impedance control").to_string();
    assert!(asked(&s).starts_with("no requirement. That is JLC04161H-7628"), "{}", asked(&s));
    assert!(s.flat("What nobody has verified").contains("the bill above is an estimate"));
    d.board.stackup = Some("JLC04161H-3313".into());
    let s = Read::new(order_sheet(&d, &l, 5));
    assert!(asked(&s).starts_with("**JLC04161H-3313**"));
    assert_eq!(s.choice("Switch on the assembly", "type of assembly"), "**Standard**");
}

/// The dearer service, with its rails and its remarks.
#[test]
fn hundred_of_the_example() {
    let (d, l) = sentinel_board();
    let s = Read::new(order_sheet(d, l, 100));
    assert!(s.text.contains("Then order 5 first"));
    let few = format!(
        "The 5 come to about {:.0} USD together, without the printed enclosure, shipping and taxes.",
        5.0 * cost(d, l, &Bodies::default(), 5).total_usd
    );
    assert!(s.flat("How to order sentinel 0.1.0").contains(&few), "{few}");
    assert_eq!(s.choice("Switch on the assembly", "type of assembly"), "**Standard**");
    assert_eq!(s.choice("Choose the board", "PCB Qty"), "100, or the next larger number there is");
    // What the sheet says to write is accepted: the limit of the example is meant for a hundred.
    assert!(s.flat("How to order sentinel 0.1.0").contains("Write `quantity 5` and `cost 8USD from 100` into `limits`"));
    let remark = s.flat("Switch on the assembly");
    assert!(remark.contains("J2 over the bottom edge.") && remark.contains("on the left and right edges (38 mm long)"), "{remark}");
    assert!(s.flat("When the boards arrive").contains("Break the strips off"));
    // 100 pictures at 0.49, and a holder at the price for 100 boards and more.
    let open = s.flat("What nobody has verified");
    assert!(open.contains("49.00 USD more") && open.contains("41.04 USD"), "{open}");
}

#[test]
fn both_sides() {
    let (d, l) = lantern_board();
    let s = Read::new(order_sheet(d, l, 5));
    check_placement(d, l, &s);
    assert_eq!(s.choice("Switch on the assembly", "side"), "Both Sides");
    assert!(s.choice("Switch on the assembly", "baking of parts, among the advanced options").contains("D1, D2, D3"));
    assert!(s.flat("Switch on the assembly").contains("Leave the remark for the assembly empty."));
    assert_eq!(s.choice("Choose the board", "PCB Color"), "Black");
    assert!(s.flat("What nobody has verified").contains("cost more with black mask"));
    assert!(!s.has("What you buy and solder yourself"), "the assembler fits everything, and there is no enclosure");
}

/// What parts do not bear, as whoever solders and cleans the board has to hear it.
#[test]
fn what_parts_do_not_bear() {
    let (d, l) = lantern_board();
    let step = "Switch on the assembly";
    let factory = |d: &Design, face| (0..d.parts.len()).filter(|p| d.fitted_by_factory(*p) && d.face_of(*p) == face).collect::<Vec<_>>();
    let (top, bottom) = (factory(d, Face::Top), factory(d, Face::Bottom));
    let mut d = d.clone();
    let name = |p: usize| lantern_board().0.parts[p].refdes.clone();
    d.parts[bottom[0]].source.handling = vec![Handling::Once, Handling::NoWash, Handling::LeaveCover];
    d.parts[bottom[1]].source.handling = vec![Handling::Last];
    // It would like to be last, too, and cannot: C046 says so, and the sheet does not promise it.
    d.parts[top[0]].source.handling = vec![Handling::Last, Handling::NoWash];
    let s = Read::new(order_sheet(&d, l, 5));
    let told = s.flat(step);
    let (a, b, c) = (name(bottom[0]), name(bottom[1]), name(top[0]));
    let last = format!(
        "Please solder the bottom side last: {a} bears the reflow oven only once; {b} must not go through the oven before the last pass."
    );
    assert!(told.contains(&last), "{told}");
    assert!(
        told.contains("Please do not wash the boards") && told.contains(&format!("Please leave the cover or membrane on {a} where")),
        "{told}"
    );
    assert!(!told.contains("Leave the remark for the assembly empty"), "{told}");
    let wet = told.split("ultrasound away from ").nth(1).unwrap().split('.').next().unwrap();
    assert!(wet.split(", ").collect::<Vec<_>>().len() == 2 && wet.contains(&a) && wet.contains(&c), "{wet}");
    let home = s.flat("When the boards arrive");
    assert!(home.contains("must not go in again") && home.contains("Do not wash the boards"), "{home}");
    // On one side nothing has to be last.
    let (d, l) = sentinel_board();
    let mut d = d.clone();
    d.parts.iter_mut().for_each(|p| p.source.handling.clear());
    let chip = factory(&d, Face::Top)[0];
    d.parts[chip].source.handling = vec![Handling::Last];
    assert!(!Read::new(order_sheet(&d, l, 5)).flat(step).contains("last"));
    d.parts[chip].source.handling = vec![Handling::Once];
    let told = Read::new(order_sheet(&d, l, 5)).flat(step);
    assert!(told.contains(&format!("{} bears the reflow oven only once.", d.parts[chip].refdes)) && !told.contains("side last"), "{told}");
}

/// The bill of the sheet is the one of the cost, less what the factory has nothing to do
/// with.
#[test]
fn bill_agrees_with_cost() {
    for (d, l) in [sentinel_board(), lantern_board()] {
        for devices in [1, 5, 7, 100] {
            let s = Read::new(order_sheet(d, l, devices));
            let rows = tables(s.section("Compare the price")).remove(0);
            let own: Vec<f64> = rows[1..rows.len() - 1].iter().map(|r| usd(&r[1])).collect();
            let sum = usd(&rows.last().unwrap()[1]);
            assert!((own.iter().sum::<f64>() - sum).abs() < 0.06, "{own:?} {sum}");
            let (each, of) = rows.last().unwrap()[2].split_once(" for one of ").unwrap();
            assert!((usd(each) - sum / f64::from(devices)).abs() < 0.011, "{each} is not {sum} / {devices}");
            assert_eq!(of, if devices == 1 { "1 device".to_string() } else { format!("{devices} devices") });
            assert!(s.text.contains(&format!("about {sum:.0} USD")) || (sum.fract() - 0.5).abs() < 0.01);

            let c = cost(d, l, &Bodies::default(), devices);
            let screws: f64 = c.extras.iter().filter(|x| x.what == "screws").map(|x| x.usd).sum();
            let hand: f64 = match s.has("What you buy and solder yourself") {
                true => tables(s.section("What you buy and solder yourself"))[0][1..].iter().map(|r| usd(&r[4])).sum(),
                false => 0.0,
            };
            let all = c.total_usd * f64::from(devices);
            let screws = screws * f64::from(devices);
            assert!((sum + hand - all).abs() < 0.06, "{devices} of {}: {sum} + {hand} (screws {screws}) is not {all}", d.name);
        }
    }
}

/// One socket at every edge, on both sides, and which edges that leaves for the rails.
#[test]
fn sockets_at_every_edge() {
    let sheet = |places: &str, count: usize| {
        let sockets: String = (0..count).map(|i| format!("usb{i}: UsbC\n")).collect();
        let source = format!(
            "use connector/usb-c\n device Edges {{ net GND ground\n {sockets} board {{ size 90mm x 80mm; finish enig\n {places} }} }}"
        );
        let mut project = nihilo_lang::Project::detached();
        project.overlay.insert("hw/main.nhl".into(), source);
        let c = nihilo_lang::compile(&project);
        let mut d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        // Only this makes the factory add rails to so few boards.
        d.parts[0].source.standard_only = true;
        let placements = d.real_parts().map(|(id, _)| nihilo_geom::place::fixed(&d, id).expect("it sits at an edge")).collect();
        let l = Layout { placements, ..Layout::default() };
        let s = Read::new(order_sheet(&d, &l, 5));
        check_placement(&d, &l, &s);
        s
    };
    for side in ["", "\n place usb0 bottom"] {
        for (edge, free, over) in [
            ("left at 40mm", "top and bottom edges (90 mm long)", "J1 over the left edge"),
            ("right at 40mm", "top and bottom edges (90 mm long)", "J1 over the right edge"),
            ("top at 45mm", "left and right edges (80 mm long)", "J1 over the top edge"),
            ("bottom at 45mm", "left and right edges (80 mm long)", "J1 over the bottom edge"),
        ] {
            let s = sheet(&format!("place usb0 edge {edge}{side}"), 1);
            let text = s.flat("Switch on the assembly");
            assert!(text.contains(free) && text.contains(over), "{edge}{side}: {text}");
            let open = s.flat("What nobody has verified");
            assert_eq!(open.contains("The places of J1 on the solder side"), !side.is_empty(), "{edge}{side}: {open}");
        }
    }
    let s = sheet("place usb0 edge left at 40mm\n place usb1 edge top at 45mm", 2);
    let text = s.flat("Switch on the assembly");
    assert!(text.contains("No two opposite edges are free") && text.contains("Ask the support") && text.contains("16.42 USD"), "{text}");
}

/// A knob is no part with an order number: whoever builds the device hears that it is missing, and from where.
#[test]
fn a_bare_shaft_is_told() {
    let sheet = |part: &str| {
        let source = format!(
            "use switch/ec11e switch/ts1187a\n device Turns {{ net GND ground\n k: {part}\n
             board {{ size 40mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm\n place k at 20mm 15mm }}\n enclosure {{ wall 2mm; below 4mm }} }}"
        );
        let mut project = nihilo_lang::Project::detached();
        project.overlay.insert("hw/main.nhl".into(), source);
        let c = nihilo_lang::compile(&project);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let placements = d.real_parts().map(|(id, _)| nihilo_geom::place::fixed(&d, id).unwrap()).collect();
        order_sheet(&d, &Layout { placements, ..Layout::default() }, 5)
    };
    let (knob, button) = (sheet("Knob"), sheet("Button"));
    assert!(knob.contains("The shaft of SW1 comes out of the case bare"), "{knob}");
    assert!(!knob.contains("what presses a button"), "no cap is printed for it: {knob}");
    assert!(!button.contains("comes out of the case bare") && button.contains("what presses a button"), "{button}");
}

/// Motors and batteries are bought and connected; nobody solders or places them.
#[test]
fn what_hangs_on_the_board() {
    let source = "use connector/header\n part Motor { class motor\n off-board\n brief \"motor with brushes\"\n \
                  source { maker \"Works\"; mpn \"M-130\"; supplier \"Motor shop\"; price 1.20USD; price 0.90USD from 10 }\n \
                  pin 1 A passive\n pin 2 B passive\n body 20mm x 25mm x 15mm }\n \
                  device Fan { net V5 5V\n net GND ground\n motor: Motor\n plug: Header4\n r: Res(1k)\n motor.A -- V5\n motor.B -- GND\n \
                  plug.P1 -- V5\n plug.P2 -- GND\n r.A -- V5\n r.B -- GND\n board { size 40mm x 40mm } }";
    let mut project = nihilo_lang::Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = nihilo_lang::compile(&project);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let l = nihilo_fab::layout(&d, &Default::default()).unwrap_or_else(|e| panic!("{}", e.render(&c.sources)));
    assert_eq!(l.placements.len(), d.parts.len() - 1);
    let s = Read::new(order_sheet(&d, &l, 10));
    let row = |t: &str| tables(s.section(t))[0][1..].to_vec();
    let motor = d.parts[d.part_by_path("motor").unwrap()].refdes.clone();
    let wanted = [motor.as_str(), "motor with brushes, Works M-130", "Motor shop", "10", "9.00"].map(String::from);
    assert_eq!(row("What you buy and connect to the board"), [wanted.to_vec()]);
    for title in ["What you buy and solder yourself", "Compare the parts"] {
        assert!(!s.has(title) || !s.flat(title).contains("M-130"), "{title}");
    }
}

/// A cell whose leads go into holes of the board is soldered, and the one who does it holds a live cell and a cutter.
#[test]
fn leads_of_a_cell_are_soldered() {
    let sheet = |holes: &str, wired: &str, class: &str| {
        let source = format!(
            "use battery/cell-pads\n use connector/header\n part Cell {{ class {class}\n off-board\n brief \"cell of 3.7 V\"\n plug \"PHR-2\"\n \
             source {{ maker \"Works\"; mpn \"LP5\"; supplier \"Cell shop\"; price 8USD }}\n \
             pin 1 PLUS passive\n pin 2 MINUS passive\n body 20mm x 25mm x 5mm }}\n \
             device Lamp {{ net V4 4V\n net GND ground\n cell: Cell\n lead: {holes}\n r: Res(1k)\n cell.PLUS -- V4\n cell.MINUS -- GND\n \
             {wired}\n r.A -- V4\n r.B -- GND\n board {{ size 40mm x 40mm }} }}"
        );
        let mut project = nihilo_lang::Project::detached();
        project.overlay.insert("hw/main.nhl".into(), source);
        let c = nihilo_lang::compile(&project);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let l = nihilo_fab::layout(&d, &Default::default()).unwrap_or_else(|e| panic!("{}", e.render(&c.sources)));
        (Read::new(order_sheet(&d, &l, 5)), d, l)
    };
    let (s, d, l) = sheet("CellPads", "lead.PLUS -- V4\n lead.MINUS -- GND", "battery");
    let name = |path: &str| d.parts[d.part_by_path(path).unwrap()].refdes.clone();
    let bought = s.flat("What you buy and connect to the board");
    assert!(
        !bought.contains("None of it is soldered") && bought.contains(&format!("{} is soldered to the board by its leads", name("cell"))),
        "{bought}"
    );
    let how = s.flat("The leads you solder yourself");
    for word in [
        "Pull every cable out of the board first",
        "Never cut both leads at once",
        "wrap its bare end",
        "Solder minus first",
        "Its plug, PHR-2, comes off",
    ] {
        assert!(how.contains(word), "{word} is missing in {how}");
    }
    // Each lead has its hole, by name and by place.
    let rows = &tables(s.section("The leads you solder yourself"))[0];
    let lead = d.part_by_path("lead").unwrap();
    let p = l.placement(lead).unwrap();
    for (pin, pad) in [("PLUS", 0), ("MINUS", 1)] {
        let (_, at, _) = p.pads(d.footprint(lead)).nth(pad).unwrap();
        let row = rows.iter().find(|r| r[1] == pin).unwrap_or_else(|| panic!("{pin}: {rows:?}"));
        assert_eq!(row[0], name("cell"));
        assert_eq!(row[2], format!("{}, {pin}", name("lead")));
        assert_eq!(row[3], format!("{:.1}, {:.1}", at.0, at.1));
    }
    // The jig feeds the board where the cell will be.
    let arrival = s.flat("When the boards arrive");
    assert!(arrival.find("test/test.py").unwrap() < arrival.find("#the-leads-you-solder-yourself").unwrap(), "{arrival}");

    // Ground goes to every socket of a board, and the minus of the cell is soldered all the same.
    let (beside, ..) = sheet("CellPads", "lead.PLUS -- V4\n lead.MINUS -- GND\n out: Header4\n out.P1 -- GND", "battery");
    let rows = &tables(beside.section("The leads you solder yourself"))[0];
    assert!(["PLUS", "MINUS"].iter().all(|pin| rows.iter().any(|r| r[1] == *pin)), "{rows:?}");
    assert!(beside.flat("The leads you solder yourself").contains("Solder minus first"));

    // A motor at the same holes cannot burn, and a cell with a plug is not soldered.
    let (motor, ..) = sheet("CellPads", "lead.PLUS -- V4\n lead.MINUS -- GND", "motor");
    let how = motor.flat("The leads you solder yourself");
    assert!(!how.contains("Never cut both leads") && !how.contains("burn"), "{how}");
    let (plugged, ..) = sheet("Header4", "lead.P1 -- V4\n lead.P2 -- GND", "battery");
    assert!(
        plugged.flat("What you buy and connect to the board").contains("None of it is soldered")
            && !plugged.has("The leads you solder yourself")
    );
}

/// The head of the sheet, the bill of the factory, what is bought elsewhere and the cost that the report tells are one sum.
#[test]
fn the_head_tells_the_whole_price() {
    for (d, l) in [sentinel_board(), lantern_board()] {
        for devices in [1, 5, 100] {
            let s = Read::new(order_sheet(d, l, devices));
            let head = &tables(&s.sections[0].1)[0];
            let bill = &head.iter().find(|r| r[0] == "bill").unwrap()[1];
            let c = cost(d, l, &Bodies::default(), devices);
            if s.has("What you buy and solder yourself") {
                let hand: f64 = tables(s.section("What you buy and solder yourself"))[0][1..].iter().map(|r| usd(&r[4])).sum();
                let told = bill.split(" to the factory and ").nth(1).unwrap().split(" USD for what you buy yourself").next().unwrap();
                // The rows are rounded each by itself.
                assert!((usd(told) - hand).abs() < 0.03, "{hand}: {bill}");
            }
            let each = format!("{:.2} USD a device", c.total_usd);
            assert_eq!(bill.contains(&each), devices > 1, "{each}: {bill}");
        }
    }
}

/// A name that is not printed has to be found some other way.
#[test]
fn names_that_are_not_printed_have_places() {
    let (d, l) = sentinel_board();
    let bare = Layout { texts: Vec::new(), ..l.clone() };
    let all = Read::new(order_sheet(d, &bare, 5));
    let row = |p: &Placement| format!("{} at {:.1}, {:.1}", d.parts[p.part].refdes, p.x_mm, p.y_mm);
    let arrival = all.flat("When the boards arrive");
    let bought = || l.placements.iter().filter(|p| !d.is_bare(p.part));
    for p in bought() {
        assert!(arrival.contains(&row(p)), "{}: {arrival}", row(p));
    }
    // With its name on the board nobody has to measure.
    let mut named = bare.clone();
    let printed = |name: &str| SilkText { text: name.into(), face: Face::Top, x_mm: 5.0, y_mm: 5.0, rot_deg: 0.0 };
    let first = bought().next().unwrap();
    let name = &d.parts[first.part].refdes;
    named.texts.push(printed(name));
    let arrival = Read::new(order_sheet(d, &named, 5)).flat("When the boards arrive");
    assert!(!arrival.contains(&row(first)), "{arrival}");
    for p in bought() {
        named.texts.push(printed(&d.parts[p.part].refdes));
    }
    assert!(!Read::new(order_sheet(d, &named, 5)).text.contains("not printed"));
}

/// No parts at all, and only such that a person fits.
#[test]
fn without_assembler() {
    let s = Read::new(order_sheet(&bare(20.0, 20.0, 0.0), &Layout::default(), 5));
    assert!(s.text.contains("No parts belong on them") && !s.has("Switch on the assembly") && !s.has("What you buy and solder yourself"));
    assert!(s.flat("Choose the board").contains("remark for the board (*PCB Remark*) empty"));

    let mut d = lantern_board().0.clone();
    d.parts.iter_mut().for_each(|p| p.source.by_hand = true);
    let s = Read::new(order_sheet(&d, &lantern_board().1, 5));
    assert!(s.text.contains("You buy and solder all parts yourself") && !s.has("Switch on the assembly"));
    let own = s.flat("What you buy and solder yourself");
    assert!(own.contains("**D2**, WS2812B-V6, 24 bit colour, one-wire chain: it goes on the solder side"), "{own}");
}

/// Names from the source cannot break the tables.
#[test]
fn awkward_names() {
    let (d, l) = lantern_board();
    let mut d = d.clone();
    d.name = "a | b\n# c".into();
    let part = d.parts.iter_mut().find(|p| p.refdes == "Q1").unwrap();
    part.source.mpn = "x | y\n| z".into();
    let s = Read::new(order_sheet(&d, l, 5));
    let parts = &tables(s.section("Compare the parts"))[0];
    assert!(parts.iter().any(|r| r[1] == "x | y | z" && r[3] == "Q1"), "{parts:?}");
    assert!(s.text.starts_with("# How to order a | b # c 0.1.0\n"), "{}", s.text.lines().next().unwrap());
    assert!(s.text.contains("`electronics/a-b-c-gerber.zip`"));
}

/// Boards nobody would order; the sheet must still be one that can be read.
#[test]
fn odd_boards() {
    let (d, l) = crowd(300);
    let s = Read::new(order_sheet(&d, &l, 30));
    assert_eq!(s.choice("Switch on the assembly", "side"), "Both Sides");
    assert!(s.flat("Compare the placement").contains("lie along their two pads: C1, C2, C3"));

    // A layout that has no place for anything yet.
    let d = &sentinel_board().0;
    let s = Read::new(order_sheet(d, &Layout::default(), 5));
    assert!(s.text.contains("You buy and solder all parts yourself"));
    assert!(cost(d, &Layout::default(), &Bodies::default(), 5).total_usd > 0.0);

    // Nothing is asked for: one is the least.
    let (d, l) = lantern_board();
    let s = Read::new(order_sheet(d, l, 0));
    assert!(s.text.contains("for 1 device ") && s.text.contains("3 bare boards are left over"), "{}", s.text);

    let mut d = bare(500.0, 20.0, 0.0);
    (d.board.color, d.board.thickness_mm, d.board.copper_um) = (String::new(), 1.2, 70.0);
    let s = Read::new(order_sheet(&d, &Layout::default(), 5));
    let open = s.flat("What nobody has verified");
    assert!(open.contains("a thickness of 1.2 mm, copper of 70 um"), "{open}");
}
