//! The cost of a device against quotes of the factory, against examples made from its
//! price list, and against sums done by hand.

mod files;

use files::*;
use nihilo_fab::{Bodies, OwnSolid};
use nihilo_ir::*;
use std::collections::BTreeMap;

/// What a whole order costs, by position; without the parts.
fn order(d: &Design, l: &Layout, devices: u32) -> BTreeMap<String, f64> {
    let c = nihilo_fab::cost(d, l, &Bodies::default(), devices);
    assert_eq!(c.quantity, devices);
    let sum: f64 = c.extras.iter().map(|x| x.usd).sum();
    assert!((c.total_usd - c.parts_usd - sum).abs() < 1e-9);
    for x in &c.extras {
        assert!(x.basis.len() > 20 && !x.basis.contains(['|', '\n']), "{x:?}");
        let old =
            x.what == "bare boards" && d.board.layers == 4 && x.basis.contains("in 2024-03") && x.basis.ends_with("prices of 2024-03");
        assert!(x.usd == 0.0 || old || x.basis.ends_with("prices of 2026-12-23"), "{x:?}");
        let numbers = |text: &str| {
            let mut all: Vec<String> = text.split(|c: char| !c.is_ascii_digit() && c != '.').map(|n| n.trim_matches('.').into()).collect();
            all.retain(|n| !n.is_empty());
            all.sort();
            all
        };
        assert_eq!(numbers(&x.basis), numbers(&x.basis_zh), "both languages say the same: {x:?}");
    }
    let out: BTreeMap<String, f64> = c.extras.iter().map(|x| (x.what.clone(), x.usd * f64::from(devices))).collect();
    assert_eq!(out.len(), c.extras.len(), "a position is there twice");
    out
}

/// The work of the assembler alone, without what is extra in the examples.
fn assembly(d: &Design, l: &Layout, devices: u32) -> f64 {
    let all = order(d, l, devices);
    all.iter().filter(|(what, _)| !["bare boards", "placement check", "screws"].contains(&what.as_str())).map(|(_, usd)| usd).sum()
}

#[track_caller]
fn assert_usd(is: f64, want: f64) {
    assert!((is - want).abs() < 0.005, "{is:.4} USD instead of {want:.4}");
}

/// Resistors in rows. The first `numbers` have a part number of their own; the others
/// share a Basic one.
fn resistors(count: usize, numbers: usize, basic: bool) -> (Design, Layout) {
    let mut source = String::from("device Rows {\n net V5 5V\n net GND ground\n board { size 100mm x 100mm; finish leaded-hasl }\n");
    source.extend((0..count).map(|i| format!("V5 -- r{i}: Res(1k) -- GND\n")));
    let mut d = compile(&(source + "}"));
    for i in 0..numbers {
        let part = d.part_by_path(&format!("r{i}")).unwrap();
        let s = &mut d.parts[part].source;
        (s.lcsc, s.mpn, s.basic) = (Some(format!("C{i}")), format!("own {i}"), basic);
    }
    let placements = d.real_parts().enumerate().map(|(i, (part, _))| Placement {
        part,
        x_mm: 3.0 + (i % 25) as f64 * 3.5,
        y_mm: 3.0 + (i / 25) as f64 * 3.5,
        rot_deg: 0.0,
        face: Face::Top,
    });
    let l = Layout { placements: placements.collect(), ..Layout::default() };
    (d, l)
}

fn service(d: &Design, l: &Layout, devices: u32) -> String {
    let c = nihilo_fab::cost(d, l, &Bodies::default(), devices);
    let basis = &c.extras.iter().find(|x| x.what == "set-up and stencil").expect("something is assembled").basis;
    basis.split(' ').next().unwrap().into()
}

/// Read from the page for quotes: 100 x 100 mm, green, 1.6 mm.
#[test]
fn bare_boards_as_quoted() {
    for (finish, totals) in
        [(Finish::LeadedHasl, [2.0, 5.0, 32.9, 85.4]), (Finish::Hasl, [3.3, 6.6, 35.4, 95.4]), (Finish::Enig, [19.7, 23.9, 56.4, 125.1])]
    {
        for (count, want) in [5, 10, 30, 100].into_iter().zip(totals) {
            let mut d = bare(100.0, 100.0, 0.0);
            d.board.finish = finish;
            assert_usd(order(&d, &Layout::default(), count)["bare boards"], want);
        }
    }
    // Smaller ones were only asked for with a finish that costs nothing.
    for (w, h, totals) in [(50.0, 50.0, [2.0, 5.0, 11.3, 27.4]), (80.0, 60.0, [2.0, 5.0, 17.9, 45.2])] {
        for (count, want) in [5, 10, 30, 100].into_iter().zip(totals) {
            let mut d = bare(w, h, 0.0);
            d.board.finish = Finish::LeadedHasl;
            let is = order(&d, &Layout::default(), count)["bare boards"];
            assert!((is - want).abs() < 0.1, "{count} of {w} x {h}: {is} instead of {want}");
        }
    }
}

/// More boards cost more, and each of them no more than before.
#[test]
fn bare_boards_in_between() {
    for (w, h, finish) in [(50.0, 38.0, Finish::Hasl), (100.0, 100.0, Finish::Enig), (200.0, 150.0, Finish::Hasl)] {
        let mut d = bare(w, h, 0.0);
        d.board.finish = finish;
        let price = |n: u32| order(&d, &Layout::default(), n)["bare boards"];
        for (n, next) in [(1, 5), (5, 6), (6, 10), (10, 11), (11, 30), (30, 31), (31, 99), (100, 101), (101, 1000), (1000, 1001)] {
            assert!(price(n) <= price(next) + 1e-9, "{n} of {w} x {h}: {} and {}", price(n), price(next));
        }
        for (n, next) in [(1, 5), (5, 10), (30, 100), (100, 1000), (1000, 10_000)] {
            assert!(price(n) / f64::from(n) > price(next) / f64::from(next) - 1e-9, "{n} of {w} x {h}");
        }
    }
}

/// Half way between two quotes everything is half way, by hand. A board that is small but
/// longer than 100 mm is not on offer.
#[test]
fn bare_boards_by_hand() {
    for (w, h, count, want) in [
        (100.0, 100.0, 20, 4.0 + 20.0 * 0.96333 + 2.05),
        (100.0, 100.0, 65, 6.0 + 65.0 * (0.96333 + 0.746) / 2.0 + 65.0 * 0.014 + 6.25),
        (120.0, 50.0, 5, 4.0 + 5.0 * 0.6 * 0.96333 + 1.3),
    ] {
        assert_usd(order(&bare(w, h, 0.0), &Layout::default(), count)["bare boards"], want);
    }
}

/// Examples made from the factory's price list, not by this program: 200 joints a board.
#[test]
fn assembly_examples() {
    let (d, l) = resistors(100, 5, false);
    for (count, want) in [(5, 26.66), (10, 28.26), (30, 34.66)] {
        assert_eq!(service(&d, &l, count), "Economic");
        assert_usd(assembly(&d, &l, count), want);
    }
    // Twenty part numbers; whether they are Basic makes no difference to this service.
    for basic in [true, false] {
        let (mut d, l) = resistors(100, 19, basic);
        d.parts[0].source.standard_only = true;
        for (count, want) in [(5, 67.27), (10, 69.67), (30, 79.27), (100, 112.87)] {
            assert_eq!(service(&d, &l, count), "Standard");
            assert_usd(assembly(&d, &l, count), want);
        }
    }
}

/// Five small boards with parts on both sides, one of which needs the dearer service.
/// On a board: 5 + 1 capacitors, 3 lights with 4 joints, a light with 2, a transistor
/// with 3, 3 resistors, a button with 4: 39 joints. Nine numbers, and a socket with 4
/// leads.
#[test]
fn small_two_sided_by_hand() {
    let (d, l) = lantern_board();
    let is = order(d, l, 5);
    assert_usd(is["set-up and stencil"], 2.0 * (25.56 + 8.21));
    assert_usd(is["feeders"], 9.0 * 1.53);
    // 39 x 5 x 0.0016 = 0.31 is less than the least charge.
    assert_usd(is["surface joints"], 5.0 * 0.48);
    assert_usd(is["joints by hand"], 3.58 + 4.0 * 5.0 * 0.0164);
    assert_usd(is["packing"], 0.50);
    assert_usd(is["bare boards"], 3.30);
    assert_usd(is["placement check"], 0.45);
    assert!(!is.contains_key("screws"), "it has no enclosure");
    assert_usd(is.values().sum(), 91.87);
}

/// A hundred of the example, 50 x 38 mm. On a board: buzzer 4, 8 capacitors, 4 diodes, a
/// light, a transistor 3, 11 resistors, sensor 4, controller 20, button 4, socket 12,
/// regulator 5: 100 joints of 22 numbers. By hand 4 pins and the 4 tabs of the socket.
#[test]
fn hundred_of_one_side_by_hand() {
    let (d, l) = sentinel_board();
    let is = order(d, l, 100);
    assert_usd(is["set-up and stencil"], 25.56 + 8.21);
    assert_usd(is["feeders"], 22.0 * 1.53);
    // 100 x 100 x 0.0016 = 16 is less than the least charge.
    assert_usd(is["surface joints"], 48.0);
    assert_usd(is["joints by hand"], 3.58 + 8.0 * 100.0 * 0.0164);
    // 19 square decimetres.
    assert_usd(is["bare boards"], 8.0 + 19.0 * 0.746 + 19.0 * 0.028 + 10.0);
    // Four to a device.
    assert_usd(is["screws"], 400.0 * 0.0069);

    // Five of them go through the cheaper service; nine numbers are not Basic.
    let is = order(d, l, 5);
    assert_usd(is["set-up and stencil"], 8.18 + 1.53);
    assert_usd(is["feeders"], 9.0 * 3.07);
    // Known before there is a board.
    let five = Design { limits: Limits { quantity: 5, ..d.limits.clone() }, ..d.clone() };
    assert_usd(nihilo_fab::feeders(&five).unwrap().usd, 9.0 * 3.07);
    assert_usd(is["surface joints"], 100.0 * 5.0 * 0.0016);
    assert_usd(is["joints by hand"], 3.58 + 8.0 * 5.0 * 0.0164);
    assert!(!is.contains_key("packing"));
    // Fifty is the smallest order.
    assert_usd(is["screws"], 50.0 * 0.0069);
}

/// What is said of a part alone is what the bill of its board says: one that the assembler has no number or no angle for, or
/// that is soldered by hand, as all that is there already, pays for no feeder.
#[test]
fn a_part_needs_a_feeder_where_its_board_pays_one() {
    let (d, _) = sentinel_board();
    let mut d = Design { limits: Limits { quantity: 5, ..d.limits.clone() }, ..d.clone() };
    let bill = |d: &Design| nihilo_fab::feeders(d).map_or(0.0, |c| c.usd);
    let all = bill(&d);
    let needs = |d: &Design, i: usize| nihilo_fab::needs_feeder(d.def(i), &d.parts[i].source);
    let one = (0..d.parts.len()).find(|i| needs(&d, *i) && d.def(*i).class == PartClass::Sensor).unwrap();
    let was = d.parts[one].source.clone();
    let without: [fn(&mut Sourcing); 3] = [|s| s.lcsc = None, |s| s.cpl = None, |s| s.by_hand = true];
    for (i, change) in without.into_iter().enumerate() {
        change(&mut d.parts[one].source);
        assert_usd(all - bill(&d), nihilo_fab::FEEDER_USD);
        assert!(!needs(&d, one), "way {i}");
        d.parts[one].source = was.clone();
    }
}

/// Prices that depend on size and number.
#[test]
fn large_boards_and_numbers() {
    let (mut d, l) = resistors(100, 0, true);
    (d.board.width_mm, d.board.height_mm) = (320.0, 220.0);
    // 704 square centimetres; no special offer for boards this large.
    let is = order(&d, &l, 5);
    assert_usd(is["large board"], 57.46);
    assert_usd(is["bare boards"], 4.0 + 5.0 * 7.04 * 0.96333);
    assert!(!is.contains_key("feeders"), "a Basic number costs nothing here");

    // The fee begins above 650 square centimetres.
    for (height, fee) in [(250.0, false), (250.1, true)] {
        (d.board.width_mm, d.board.height_mm) = (260.0, height);
        assert_eq!(order(&d, &l, 5).contains_key("large board"), fee, "{height}");
    }

    // The cheaper service has one price, for 50 x 1040 joints as well.
    let (d, l) = resistors(520, 0, true);
    assert_eq!(service(&d, &l, 50), "Economic");
    assert_usd(order(&d, &l, 50)["surface joints"], 52_000.0 * 0.0016);

    // 200 x 400 joints are more than 50,000, 200 x 1000 more than 100,000.
    let (d, l) = resistors(200, 0, true);
    assert_usd(order(&d, &l, 200)["surface joints"], 200.0 * 400.0 * 0.0013);
    assert_usd(order(&d, &l, 1000)["surface joints"], 1000.0 * 400.0 * 0.0012);

    // Leads: 10,000 at the full price, then less.
    let (d, l) = sentinel_board();
    assert_usd(order(d, l, 1250)["joints by hand"], 3.58 + 10_000.0 * 0.0164);
    assert_usd(order(d, l, 1251)["joints by hand"], 3.58 + 10_008.0 * 0.015);
    assert_usd(order(d, l, 4000)["joints by hand"], 3.58 + 32_000.0 * 0.012);
}

/// What is published about four and six layers comes out again, and everything between is
/// called an estimate.
#[test]
fn boards_of_more_than_two_layers() {
    let (mut d, l) = resistors(4, 0, true);
    let bare = |d: &Design, devices: u32| {
        let c = nihilo_fab::cost(d, &l, &Bodies::default(), devices);
        let x = c.extras.iter().find(|x| x.what == "bare boards").unwrap().clone();
        (order(d, &l, devices)["bare boards"], x.basis.contains("an estimate") && x.basis_zh.contains("估计值"), c.as_of.unwrap())
    };
    let two = [30, 100].map(|n| bare(&d, n).0);
    d.board.layers = 4;
    assert_eq!(bare(&d, 5), (7.0, false, "2026-12-23".into()));
    let (hundred, estimate, day) = bare(&d, 100);
    assert_usd(hundred, 106.30);
    assert!(estimate && day == "2024-03");
    let thirty = bare(&d, 30).0;
    assert!(two[0] < thirty && thirty < hundred && thirty / 30.0 > hundred / 100.0, "{thirty}");
    (d.board.layers, d.board.finish) = (6, Finish::Enig);
    assert_eq!(bare(&d, 5).0, 35.0);
    d.board.height_mm = 80.0;
    let (hundred, estimate, _) = bare(&d, 100);
    assert!(estimate && (670.0..950.0).contains(&hundred), "{hundred}");

    // The Economic service takes the usual build only, and of six layers only green and gold.
    for (layers, finish, stackup, devices, want) in [
        (4, Finish::Hasl, None, 50, "Economic"),
        (4, Finish::Hasl, Some("JLC04161H-7628"), 5, "Economic"),
        (4, Finish::Hasl, Some("JLC04161H-3313"), 5, "Standard"),
        (6, Finish::Enig, None, 30, "Economic"),
        (6, Finish::Enig, None, 31, "Standard"),
        (6, Finish::Enig, Some("JLC06161H-7628"), 5, "Standard"),
    ] {
        (d.board.layers, d.board.finish, d.board.stackup) = (layers, finish, stackup.map(String::from));
        assert_eq!(service(&d, &l, devices), want, "{layers} layers, {stackup:?}, {devices} pieces");
    }
}

/// The table of boards that the cheaper service takes, row by row, and next to it.
#[test]
fn which_service() {
    use Finish::*;
    let (d, l) = resistors(4, 0, true);
    for (mm, color, finish, devices, cheap) in [
        (1.6, "green", Hasl, 2, true),
        (1.6, "green", Enig, 50, true),
        (1.6, "green", Hasl, 51, false),
        (1.6, "black", LeadedHasl, 50, true),
        (1.6, "black", Enig, 5, false),
        (1.6, "blue", Hasl, 30, true),
        (1.6, "blue", Hasl, 31, false),
        (1.6, "purple", LeadedHasl, 5, true),
        (1.6, "purple", Enig, 5, false),
        (1.6, "red", LeadedHasl, 30, true),
        (1.6, "red", Hasl, 5, false),
        (1.6, "white", LeadedHasl, 5, true),
        (1.6, "white", Hasl, 5, false),
        (1.6, "yellow", Hasl, 5, false),
        (0.8, "green", Hasl, 30, true),
        (0.8, "green", Hasl, 31, false),
        (0.8, "black", Hasl, 5, false),
        (0.8, "green", Enig, 5, false),
        (1.0, "black", Hasl, 30, true),
        (1.2, "green", LeadedHasl, 2, true),
        (1.2, "blue", Hasl, 5, false),
        (2.0, "green", Hasl, 5, false),
    ] {
        let mut d = d.clone();
        (d.board.thickness_mm, d.board.color, d.board.finish) = (mm, color.into(), finish);
        let want = if cheap { "Economic" } else { "Standard" };
        assert_eq!(service(&d, &l, devices), want, "{mm} mm {color} {finish:?}, {devices} pieces");
    }

    // Of four layers it takes green ones only. That block of the table begins again at 1 mm.
    for (mm, color, finish, devices, cheap) in [
        (1.6, "green", Hasl, 50, true),
        (1.6, "green", Enig, 50, true),
        (1.6, "green", Hasl, 51, false),
        (1.6, "black", Hasl, 5, false),
        (1.6, "blue", Hasl, 5, false),
        (1.6, "red", LeadedHasl, 5, false),
        (1.2, "green", Hasl, 50, true),
        (1.2, "green", Hasl, 51, false),
        (1.2, "black", Hasl, 5, false),
        (1.2, "green", Enig, 5, false),
        (1.0, "green", LeadedHasl, 30, true),
        (1.0, "green", Hasl, 31, false),
        (1.0, "black", Hasl, 5, false),
        (0.8, "green", Hasl, 5, false),
    ] {
        let mut d = d.clone();
        (d.board.layers, d.board.thickness_mm, d.board.color, d.board.finish) = (4, mm, color.into(), finish);
        let want = if cheap { "Economic" } else { "Standard" };
        assert_eq!(service(&d, &l, devices), want, "four layers, {mm} mm {color} {finish:?}, {devices} pieces");
    }

    let with = |change: &dyn Fn(&mut Design, &mut Layout)| {
        let (mut d, mut l) = (d.clone(), l.clone());
        change(&mut d, &mut l);
        service(&d, &l, 5)
    };
    assert_eq!(with(&|_, _| {}), "Economic");
    assert_eq!(with(&|_, l| l.placements.iter_mut().for_each(|p| p.face = Face::Bottom)), "Economic");
    assert_eq!(with(&|_, l| l.placements[0].face = Face::Bottom), "Standard");
    assert_eq!(with(&|d, _| d.parts[0].source.standard_only = true), "Standard");
    assert_eq!(with(&|d, _| d.board.width_mm = 501.0), "Standard");
    assert_eq!(with(&|d, _| d.board.height_mm = 9.9), "Standard");
    // What a person fits does not matter to the assembler.
    assert_eq!(
        with(&|d, l| {
            l.placements[0].face = Face::Bottom;
            (d.parts[0].source.by_hand, d.parts[0].source.standard_only) = (true, true);
        }),
        "Economic"
    );
}

/// The cheaper service takes no fewer than five blue boards. Five there cost less than
/// three from the other one, so five are fitted, and the parts bought for them.
#[test]
fn a_few_more_are_cheaper() {
    let (mut d, l) = resistors(4, 0, true);
    d.board.color = "blue".into();
    d.parts[0].source.price_usd = vec![(1, 1.0)];
    (d.parts[0].source.mpn, d.parts[0].source.lcsc) = ("dear".into(), Some("C1".into()));
    let c = nihilo_fab::cost(&d, &l, &Bodies::default(), 3);
    assert_eq!(service(&d, &l, 3), "Economic");
    let dear = c.lines.iter().find(|b| b.source.mpn == "dear").unwrap();
    assert_eq!((dear.buy, dear.usd), (5, Some(5.0)));
    // One device: neither service fits a single board.
    for (color, by) in [("green", "Economic"), ("yellow", "Standard")] {
        d.board.color = color.into();
        assert_eq!(service(&d, &l, 1), by);
        let c = nihilo_fab::cost(&d, &l, &Bodies::default(), 1);
        let dear = c.lines.iter().find(|b| b.source.mpn == "dear").unwrap();
        assert_eq!((dear.buy, c.quantity), (2, 1));
    }
}

/// Nobody has looked up what a magnet costs, so the cost says that it lacks them, and the list says what to buy.
#[test]
fn magnets_are_bought() {
    let (d, l) = sentinel_board();
    let mut d = d.clone();
    let one = |x_mm| Magnet { across_mm: 10.0, thick_mm: 2.0, face: Face::Bottom, x_mm, y_mm: 9.0 };
    d.enclosure.as_mut().unwrap().magnets = vec![one(9.0), one(40.0)];
    let c = nihilo_fab::cost(&d, l, &Bodies::default(), 5);
    assert_usd(c.total_usd, nihilo_fab::cost(&sentinel_board().0, l, &Bodies::default(), 5).total_usd);
    let lacks = c.extras.iter().find(|x| x.what == "parts without a price").expect("a price is missing");
    assert!(lacks.basis.contains("2 x magnet 10 x 2 mm"), "{}", lacks.basis);
    d.limits.quantity = 5;
    let files = nihilo_fab::factory_files(&d, l);
    let list = files.iter().find(|f| f.0 == "purchase.csv").map(|f| String::from_utf8_lossy(&f.1).into_owned()).unwrap();
    let line = list.lines().find(|l| l.contains("magnet")).unwrap_or_else(|| panic!("{list}"));
    assert!(line.contains("10 x 2 mm") && line.contains("2,10"), "{line}");
    assert!(nihilo_fab::order_sheet(&d, l, 5).contains("Glue the magnets"));
}

/// The magnet of a shaft is no part of the board and has to be bought all the same, and who mounts it reads how.
#[test]
fn the_magnet_of_a_shaft_is_bought() {
    let (d, l) = sentinel_board();
    let mut d = d.clone();
    let over = d.real_parts().next().unwrap().0;
    d.board.shaft_magnets = vec![ShaftMagnet {
        across_mm: 6.0,
        wide_mm: None,
        thick_mm: 2.5,
        grade: "N35".into(),
        over,
        gap_mm: Range::new(0.5, 2.0),
        outside: true,
    }];
    let list = nihilo_fab::factory_files(&d, l);
    let list = list.iter().find(|f| f.0 == "purchase.csv").map(|f| String::from_utf8_lossy(&f.1).into_owned()).unwrap();
    assert!(list.lines().any(|x| x.starts_with("you,") && x.contains("6 x 2.5 mm, N35, magnetized across")), "{list}");
    let sheet = nihilo_fab::order_sheet(&d, l, 5);
    assert!(sheet.contains("0.5 to 2 mm from the outside of the lid") && !sheet.contains("Glue the magnets"), "{sheet}");
}

/// Two screws a door, with a length of their own.
#[test]
fn a_door_needs_screws() {
    let (d, l) = sentinel_board();
    let mut d = d.clone();
    let screws = |d: &Design, what: &str| nihilo_fab::cost(d, l, &Bodies::default(), 100).extras.into_iter().find(|x| x.what == what);
    assert!(screws(&d, "screws of the doors").is_none());
    d.enclosure.as_mut().unwrap().doors = vec![Door { wide_mm: 30.0, high_mm: 20.0, face: Face::Bottom, x_mm: 25.0, y_mm: 25.0 }; 2];
    let found = screws(&d, "screws of the doors").expect("they cost something");
    assert!(found.usd > 0.0 && found.basis.contains("4 x M"), "{}", found.basis);
    let beside = nihilo_fab::Beside { screw_mm: Some(6.0), door_mm: Some(8.0), ..Default::default() };
    let text = |name: &str| {
        let files = nihilo_fab::factory_files_with(&d, l, &beside);
        files.into_iter().find(|f| f.0 == name).map(|f| String::from_utf8_lossy(&f.1).into_owned()).unwrap()
    };
    let list = text("purchase.csv");
    let line = list.lines().find(|l| l.contains("doors")).unwrap_or_else(|| panic!("{list}"));
    assert!(line.contains("x 8 mm") && line.contains(",4,"), "{line}");
    let sheet = nihilo_fab::order_sheet_with(&d, l, 5, &beside);
    assert!(sheet.contains("closes a hole in the case with 4 screws, 8 mm long"), "{sheet}");
}

fn case(case_cm3: f64) -> Bodies {
    Bodies { case_cm3, solids: Vec::new() }
}

/// What is printed beside the board is paid as the enclosure is; what nobody quotes a price for is named.
#[test]
fn solids_cost_their_plastic() {
    let (d, l) = sentinel_board();
    let solid = |name: &str, count, cm3, material: &str, printed| OwnSolid {
        exact: true,
        name: name.into(),
        how: format!("made of {material}"),
        count,
        cm3,
        material: material.into(),
        printed,
        bought: false,
    };
    let with = |solids: Vec<OwnSolid>| nihilo_fab::cost(d, l, &Bodies { case_cm3: 0.0, solids }, 100);
    let bare = with(Vec::new()).total_usd;
    // 484 g of PLA at 19.99 a kilogram, and twice 10 cm3 of 1.07 g at 29.99.
    let all = with(vec![
        solid("Block", 1, 484.0 / 1.24, "PLA", true),
        solid("Foot", 2, 10.0, "asa", true),
        solid("Arm", 1, 100.0, "6061", false),
        solid("Cog", 1, 5.0, "PA12", true),
    ]);
    assert_usd(all.total_usd - bare, 0.484 * 19.99 + 20.0 * 1.07 * 0.02999);
    let said = |what: &str| all.extras.iter().filter(|x| x.what == what).map(|x| x.basis.as_str()).collect::<Vec<_>>().join("\n");
    assert!(said("printed solids").contains("2 x Foot") && said("printed solids").contains("484 g"), "{}", said("printed solids"));
    let without = said("solids without a price");
    assert!(without.contains("Arm (made of 6061), Cog"), "{without}");
}

#[test]
fn plastic_and_days() {
    let (d, l) = sentinel_board();
    let plastic = |d: &Design| {
        let c = nihilo_fab::cost(d, l, &case(24.0), 100);
        c.extras.into_iter().find(|x| x.what == "printed plastic").expect("there is an enclosure")
    };
    // 24 cm3 of 1.27 g at 20.99 a kilogram.
    let item = plastic(d);
    assert_usd(item.usd, 24.0 * 1.27 * 0.02099);
    assert!(item.basis.contains("PETG"));
    let mut other = d.clone();
    other.enclosure.as_mut().unwrap().material = "PLA".into();
    assert_usd(plastic(&other).usd, 24.0 * 1.24 * 0.01999);
    // An unknown material is not passed off as a known one.
    other.enclosure.as_mut().unwrap().material = "oak".into();
    assert!(plastic(&other).basis.contains("no price is known for oak"));

    // The report is as old as its oldest price.
    assert_eq!(nihilo_fab::cost(d, l, &Bodies::default(), 5).as_of.as_deref(), Some("2026-12-23"));
    let mut old = d.clone();
    old.parts.iter_mut().find(|p| p.refdes == "U2").unwrap().source.as_of = Some("2026-10-01".into());
    assert_eq!(nihilo_fab::cost(&old, l, &Bodies::default(), 5).as_of.as_deref(), Some("2026-10-01"));
}

/// A part without a price is named, not taken for nothing.
#[test]
fn unknown_prices_are_named() {
    let (d, l) = sentinel_board();
    let mut d = d.clone();
    d.parts.iter_mut().find(|p| p.refdes == "U2").unwrap().source.price_usd.clear();
    let c = nihilo_fab::cost(&d, l, &Bodies::default(), 5);
    let named = c.extras.iter().find(|x| x.what == "parts without a price").expect("somebody has to say it");
    assert!(named.basis.contains("U2"), "{named:?}");
}

/// Nothing to assemble, nothing to pay for it.
#[test]
fn bare_board_only() {
    let is = order(&bare(20.0, 20.0, 0.0), &Layout::default(), 5);
    assert_eq!(is.keys().collect::<Vec<_>>(), ["bare boards"]);
}

/// Three kinds of board in two machines. Every order at the factory costs what it costs alone;
/// what a person buys is bought once.
#[test]
fn boards_of_a_machine() {
    use nihilo_fab::{Job, machine_cost};
    // Nobody is said to fit R1 and R2, the two with a number of their own.
    let by_hand = |count: usize| {
        let (mut d, l) = resistors(count, 2, true);
        for part in d.parts.iter_mut().filter(|p| p.refdes == "R1" || p.refdes == "R2") {
            part.source = Sourcing {
                mpn: "wire".into(),
                price_usd: vec![(1, 0.5), (50, 0.25)],
                as_of: Some("2026-12-01".into()),
                ..Sourcing::default()
            };
        }
        (d, l)
    };
    let (sentinel, one, other) = (sentinel_board(), by_hand(20), by_hand(30));
    let jobs = [
        Job { name: "hub", d: &sentinel.0, l: &sentinel.1, bodies: case(10.0), each: 1 },
        Job { name: "one", d: &one.0, l: &one.1, bodies: case(0.0), each: 6 },
        Job { name: "other", d: &other.0, l: &other.1, bodies: case(0.0), each: 2 },
    ];
    let all = machine_cost(&jobs, 4);
    let orders: Vec<_> = all.orders.iter().map(|o| (o.name.as_str(), o.needed, o.boards, o.assembled, o.service)).collect();
    let economic = Some("Economic");
    assert_eq!(orders, [("hub", 4, 5, 4, economic), ("one", 24, 24, 24, economic), ("other", 8, 10, 8, economic)]);

    // 2 x 6 + 2 x 2 wires a machine: 64 cost 0.25 each. For itself, `one` needs 48 at 0.50.
    let wire = all.parts.iter().find(|p| p.source.mpn == "wire").unwrap();
    assert_eq!((wire.on.clone(), wire.count, wire.buy), (vec![("one".into(), 2), ("other".into(), 2)], 16, 64));
    assert!(!wire.by_assembler);
    assert_usd(wire.usd.unwrap(), 16.0);
    let alone = |j: &Job| nihilo_fab::cost(j.d, j.l, &j.bodies, 4 * j.each).total_usd * f64::from(4 * j.each);
    let apart: f64 = jobs.iter().map(alone).sum();
    assert_usd(all.usd, apart - 48.0 * 0.5 - 16.0 * 0.5 + 16.0);
    assert_eq!(all.as_of, "2026-12-01");

    // The plain resistor is on all of them; each order pays for its own.
    let plain = all.parts.iter().find(|p| p.by_assembler && p.on.len() > 1).unwrap();
    let on = [("hub", 2), ("one", 18), ("other", 28)].map(|(name, count)| (name.to_string(), count));
    assert_eq!((plain.on.as_slice(), plain.count), (&on[..], 2 + 18 * 6 + 28 * 2));
    let csv = all.parts_csv();
    assert_eq!(csv.lines().count(), 1 + all.parts.len());
    assert!(csv.contains("\"2 x one, 2 x other\",16,64,16,2026-12-01,,wire,"), "{csv}");

    // One machine of one board costs what the board costs.
    let single = machine_cost(&jobs[..1], 5);
    assert_usd(single.usd, nihilo_fab::cost(jobs[0].d, jobs[0].l, &case(10.0), 5).total_usd * 5.0);
}
