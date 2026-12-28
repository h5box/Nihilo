mod common;

use common::{Dir, describe, device, devices_with, follow, placed, scatter, sentinel, write};
use nihilo_geom::exact::{circle, intersect, rounded_rect, subtract};
use nihilo_ir::{Design, Diags, Face, Layout, PadKind, PartClass, Probe, TestPlan};
use nihilo_mech::jig;
use std::path::PathBuf;

/// A contact for every test point, and for every lead that comes through the board in a
/// round hole.
fn plan(d: &Design, l: &Layout) -> TestPlan {
    let mut plan = TestPlan::default();
    for p in &l.placements {
        let round = |q: &&nihilo_ir::Pad| q.kind == PadKind::Tht && q.drill.is_some_and(|(a, b)| a == b);
        let below = p.face == Face::Bottom;
        let mut add = |at_mm, from_below| {
            let name = format!("P{}", plan.probes.len() + 1);
            plan.probes.push(Probe { name, net: 0, at_mm, from_below });
        };
        if d.def(p.part).class == PartClass::TestPoint {
            add((p.x_mm, p.y_mm), below);
        }
        d.footprint(p.part).pads.iter().filter(round).for_each(|q| add(p.apply((q.x, q.y)), !below));
    }
    plan
}

fn hand_over(dir: PathBuf, d: &Design, l: &Layout, plan: &TestPlan, solids: &[nihilo_mech::Solid]) -> PathBuf {
    let mut about = describe(d, l);
    let probe = |p: &Probe| serde_json::json!({ "name": p.name, "at": p.at_mm, "below": p.from_below });
    about["probes"] = plan.probes.iter().map(probe).collect();
    write(&dir, about, &solids.iter().collect::<Vec<_>>());
    dir
}

/// Makes a jig for every device and returns what was refused. The referee, who takes his
/// time, puts those together and tests boards in them whose names begin like one of
/// `closely`.
fn try_out(name: &str, devices: &[(String, Design, Layout)], closely: &[&str]) -> Vec<(String, Diags)> {
    let dir = Dir::new(name);
    let (mut cases, mut refused) = (Vec::new(), Vec::new());
    for (name, d, l) in devices {
        let plan = plan(d, l);
        assert!(!plan.probes.is_empty(), "{name}");
        match jig(d, l, &plan) {
            Ok(solids) if closely.iter().any(|c| name.starts_with(c)) => {
                cases.push(hand_over(dir.0.join(name.replace(' ', "-")), d, l, &plan, &solids));
            }
            Ok(_) => {}
            Err(e) => refused.push((name.clone(), e)),
        }
    }
    let found = common::referee("jig.py", &cases).unwrap_or_default();
    found.iter().for_each(|f| println!("{f}"));
    let wrong: Vec<String> = found.iter().filter(|f| f["wrong"] != serde_json::json!([])).map(|f| format!("{:#}", f)).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    refused
}

/// Test points on both sides.
fn devices() -> Vec<(&'static str, Design)> {
    let below: Vec<String> = (1..=5).map(|k| format!("t{k}: TestPoint")).collect();
    let sides: Vec<String> = (1..=5).map(|k| format!("place t{k} bottom")).collect();
    devices_with(&format!("{}; t6: TestPoint", below.join("; ")), &sides.join("; "))
}

#[test]
fn the_sample_is_held() {
    let d = sentinel();
    let some: Vec<_> = (0..3).map(|seed| placed("sentinel", &d, seed).expect("there is room")).collect();
    let refused = try_out("jig-sample", &some, &["sentinel 0"]);
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn all_kinds_of_boards_are_held() {
    let some: Vec<_> = devices().iter().map(|(name, d)| placed(name, d, 0).expect("there is room")).collect();
    assert!(some.len() > 20);
    let refused = try_out("jig-devices", &some, &["display below", "socket on every edge"]);
    // Low lights only, and four screws in a rectangle: nothing tells one end of that
    // board from the other.
    let names: Vec<&str> = refused.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(names, ["row of lights 0"], "{refused:?}");
}

/// All contacts in the clamp, between the parts, and none in the bed.
#[test]
fn a_board_is_touched_from_above_alone() {
    let points: Vec<String> = (1..=5).map(|k| format!("t{k}: TestPoint")).collect();
    let devices = devices_with(&points.join("; "), "");
    let mut cases = Vec::new();
    let dir = Dir::new("jig-above");
    for (name, d) in devices.iter().filter(|d| ["tiny", "display below"].contains(&d.0)) {
        let (name, d, l) = placed(name, d, 0).expect("there is room");
        let mut plan = plan(&d, &l);
        plan.probes.retain(|p| !p.from_below);
        assert!(plan.probes.len() >= 5, "{name}");
        let solids = jig(&d, &l, &plan).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        cases.push(hand_over(dir.0.join(name.replace(' ', "-")), &d, &l, &plan, &solids));
    }
    assert_eq!(cases.len(), 2);
    let found = common::referee("jig.py", &cases).unwrap_or_default();
    assert!(found.iter().all(|f| f["wrong"] == serde_json::json!([])), "{found:#?}");
}

/// A referee that finds nothing wrong with broken parts would be worth nothing. Faults
/// that do not hide each other share a jig.
#[test]
fn the_referee_sees_faults() {
    let (_, d) = devices().into_iter().find(|d| d.0 == "tiny").unwrap();
    let l = scatter(&d, 0).unwrap();
    let plan = plan(&d, &l);
    let contact = plan.probes.iter().find(|p| p.from_below).unwrap().at_mm;
    let (button, led) = ((11.0, 5.0), (11.0, 12.0));
    // The part, whether something is put there or taken away, from and to in z, where.
    let one = [
        ("jig-bed", false, (-1.6, 5.0), rounded_rect((-0.7, -0.7), (22.7, 16.7), 0.0), "the board lies loose"),
        ("jig-bed", false, (-20.0, 0.0), circle(contact, 1.1), "is too wide"),
        ("jig-clamp", true, (2.0, 12.0), circle(led, 1.7), "of the light of led"),
    ];
    let other = [
        ("jig-clamp", true, (1.0, 6.0), circle(button, 1.0), "sw and jig-clamp share"),
        ("jig-bed", false, (-1.6, 5.0), circle((2.5, 2.5), 1.5), "no pin fills the screw hole at 2.5 2.5"),
        // What keeps the button out of the clamp when the board lies turned.
        ("jig-clamp", false, (0.0, 2.0), rounded_rect((6.5, 7.5), (15.5, 15.5), 0.0), "goes in turned by 180"),
    ];
    let faults = [one.to_vec(), other.to_vec()];
    let dir = Dir::new("jig-faults");
    let cases = faults.iter().enumerate().map(|(k, faults)| {
        let mut solids = jig(&d, &l, &plan).unwrap();
        for (part, more, (from, to), area, _) in faults {
            let s = solids.iter_mut().find(|s| s.name == *part).unwrap();
            let area = std::slice::from_ref(area);
            if *more { s.add(*from, *to, area) } else { s.cut(*from, *to, area) }
        }
        hand_over(dir.0.join(k.to_string()), &d, &l, &plan, &solids)
    });
    let found = common::referee("jig.py", &cases.collect::<Vec<_>>()).unwrap_or_default();
    for (f, says) in found.iter().zip(&faults).flat_map(|(f, faults)| faults.iter().map(move |x| (f, x.4))) {
        assert!(f["wrong"].to_string().contains(says), "{says}, not {f:#}");
    }
}

/// All devices before the referee; [`common::campaign`] says how to pick some of them.
#[test]
#[ignore = "takes minutes"]
fn campaign() {
    let some = common::campaign(devices());
    let refused = try_out("jig-campaign", &some, &[""]);
    common::print_refused(&some, &refused);
}

/// Everything that cannot be made is refused, and what the help says helps.
#[test]
fn a_refusal_says_what_to_do() {
    let three = "size 50mm x 36mm; corner 2mm; hole \"M2.5\" at 3.5mm 3.5mm; hole \"M2.5\" at 46.5mm 3.5mm; hole \"M2.5\" at 10mm 32.5mm";
    let four = "size 50mm x 36mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place t at 25mm 18mm; place l at 25mm 12mm";
    let full = "size 32mm x 30mm; corner 2mm; place o at 16mm 15mm; place t at 16mm 15mm; place t bottom";
    // Parts, board, where to move away from, what the message says, and the board
    // after doing what the help says where that is not to move a part.
    let cases = [
        (
            "t: TestPoint",
            format!("{three}; place t at 0.4mm 18mm"),
            (0.0, 18.0),
            "P1 at 0.4 mm 18.0 mm is not on the board, or right at its edge",
            "",
        ),
        (
            "t: TestPoint",
            format!("{three}; place t at 6mm 3.5mm"),
            (3.5, 3.5),
            "P1 is where the board rests around the screw hole at 3.5 mm 3.5 mm",
            "",
        ),
        ("t: TestPoint; o: Oled096", format!("{three}; place o at 28mm 17mm; place t at 22mm 14mm"), (28.0, 17.0), "P5 is under o", ""),
        (
            "t: TestPoint; b: Button",
            format!("{three}; place b at 25mm 18mm; place t at 28.4mm 18mm"),
            (25.0, 18.0),
            "P1 is right beside b",
            "",
        ),
        (
            "t: TestPoint; h: Header4",
            format!("{three}; place h at 25mm 18mm; place t at 28mm 18mm"),
            (25.0, 18.0),
            "h reaches 8.6 mm out of the board and leaves no room",
            "",
        ),
        (
            "a: TestPoint; b: TestPoint",
            format!("{three}; place a at 25mm 18mm; place b at 27mm 18mm"),
            (25.0, 18.0),
            "P1 and P2 are 2.0 mm apart",
            "",
        ),
        (
            "t: TestPoint; l: Led(red)",
            format!("{three}; place l at 25mm 18mm; place t at 25mm 19.5mm"),
            (25.0, 18.0),
            "P1 would hide the light of l",
            "",
        ),
        (
            "t: TestPoint; u: UsbC",
            format!("{three}; place t at 25mm 18mm; place u at 25mm 3mm rot 30deg"),
            (0.0, 0.0),
            "the plug of u comes at a slant",
            "place u edge bottom at 25mm; place t at 25mm 18mm",
        ),
        (
            "t: TestPoint",
            format!("{three}; place t at 25mm 18mm; hole \"M2.5\" at 30mm 10mm; hole \"M2.5\" at 33.2mm 10mm"),
            (0.0, 0.0),
            "the screw holes at 30.0 mm 10.0 mm and 33.2 mm 10.0 mm are 3.2 mm apart, the pins of the jig need 3.6 mm",
            "place t at 25mm 18mm",
        ),
        (
            "t: TestPoint; l: Led(red)",
            four.into(),
            (0.0, 0.0),
            "the board would go into the jig upside down as well",
            "place t at 25mm 18mm; place l at 25mm 12mm",
        ),
        (
            "t: TestPoint; o: Oled096",
            full.into(),
            (0.0, 0.0),
            "the board would tilt in the jig",
            "place t at 25mm 18mm; place o at 28mm 17mm; place t bottom",
        ),
    ];
    for (parts, board, from, says, then) in cases {
        let mut d = common::device(parts, &board, "");
        let place = |d: &Design| {
            let fixed = d.real_parts().map(|(id, _)| nihilo_geom::place::fixed(d, id).expect("every part here has its place"));
            Layout { placements: fixed.collect(), ..Layout::default() }
        };
        let (mut l, mut said) = (place(&d), String::new());
        let made = (0..6).any(|_| match jig(&d, &l, &plan(&d, &l)) {
            Ok(_) => true,
            Err(e) => {
                assert!(e.0.iter().all(|x| x.code == "M002" && x.help.is_some()), "{e:?}");
                said += &e.render(&Default::default());
                if then.is_empty() {
                    e.0.iter().for_each(|x| follow(x.help.as_deref().unwrap(), &mut d, &mut l, from));
                } else {
                    d = common::device(parts, &format!("{three}; {then}"), "");
                    l = place(&d);
                }
                false
            }
        });
        assert!(made && said.contains(says), "{says}, not:\n{said}");
    }
}

/// Contacts from above, close to a light: the clamp hides no more of it than the ring
/// around the receptacle needs.
#[test]
fn a_light_stays_in_sight() {
    for (k, by) in [1.61, 1.9, 2.3, 2.6, 2.8, 3.3].into_iter().enumerate() {
        let (sin, cos) = (0.5 * k as f64 + 1.2).sin_cos();
        let (x, y) = (25.0 + by * cos, 18.0 + by * sin);
        let board =
            "size 50mm x 36mm; corner 2mm; hole \"M2.5\" at 3.5mm 3.5mm; hole \"M2.5\" at 46.5mm 3.5mm; hole \"M2.5\" at 10mm 32.5mm";
        let d = common::device("l: Led(red); t: TestPoint", &format!("{board}; place l at 25mm 18mm; place t at {x:.3}mm {y:.3}mm"), "");
        let fixed = d.real_parts().map(|(id, _)| nihilo_geom::place::fixed(&d, id).expect("both have their place"));
        let l = Layout { placements: fixed.collect(), ..Layout::default() };
        let solids = jig(&d, &l, &plan(&d, &l)).unwrap();
        let clamp = solids.iter().find(|s| s.name == "jig-clamp").unwrap();
        let free = subtract(&[circle((25.0, 18.0), 1.0)], &[circle((x, y), 1.61)]);
        let top = clamp.bounds().unwrap().1[2];
        for z in (0..).map(|i| 0.05 + 0.1 * f64::from(i)).take_while(|z| *z < top) {
            let hidden: f64 = intersect(clamp.section(z), &free).iter().map(|a| a.size()).sum();
            assert!(hidden < 1e-6, "{by}: {hidden:.2} mm2 hidden at {z:.2}");
        }
    }
}

/// Parts may come up to the edge of what the board keeps free around a screw.
#[test]
fn a_part_may_stand_beside_a_screw() {
    for (thread, keepout) in [("M2", 4.4), ("M2.5", 5.4), ("M3", 6.4)] {
        for side in ["", "; place o bottom"] {
            // The body of the display ends 13.9 mm beside its middle.
            let x = 18.0 + 13.9 + keepout / 2.0;
            let holes = [(4.0, 4.0), (56.0, 4.0), (45.0, 46.0), (x, 25.0)].map(|(x, y)| format!("hole \"{thread}\" at {x}mm {y}mm"));
            let board =
                format!("size 60mm x 50mm; corner 2mm; {}; place o at 18mm 25mm rot 90deg{side}; place t at 45mm 25mm", holes.join("; "));
            let d = common::device("o: Oled096; t: TestPoint", &board, "below 8mm; above 3mm");
            let fixed = d.real_parts().map(|(id, _)| nihilo_geom::place::fixed(&d, id).expect("both have their place"));
            let l = Layout { placements: fixed.collect(), ..Layout::default() };
            let gap = l.placements.iter().map(|p| nihilo_geom::place::Footing::new(&d, p)).find_map(|f| f.clash_with_board(&d));
            assert!(gap.is_none(), "{thread}{side}");
            let made = [jig(&d, &l, &plan(&d, &l)).map(|_| ()), nihilo_mech::enclosure(&d, &l).map(|_| ())];
            assert!(made.iter().all(|m| m.is_ok()), "{thread}{side}: {made:?}");
        }
    }
}

#[test]
fn no_probes_no_jig() {
    let d = sentinel();
    assert!(jig(&d, &scatter(&d, 1).unwrap(), &TestPlan::default()).unwrap().is_empty());
}

/// What the sample takes, in time and in bytes.
#[test]
#[ignore = "only prints"]
fn speed() {
    let d = sentinel();
    let l = scatter(&d, 1).unwrap();
    let plan = plan(&d, &l);
    let start = std::time::Instant::now();
    let parts = jig(&d, &l, &plan).unwrap();
    let solids = start.elapsed();
    let bytes: usize = parts.iter().map(|s| s.step().len() + s.stl().len()).sum();
    println!("solids after {solids:.0?}, files after {:.0?}, {} kB in all", start.elapsed(), bytes / 1000);
}

#[test]
fn the_same_input_gives_the_same_bytes() {
    let d = sentinel();
    let l = scatter(&d, 1).unwrap();
    let bytes = || jig(&d, &l, &plan(&d, &l)).unwrap().iter().map(|s| (s.name.clone(), s.step(), s.stl())).collect::<Vec<_>>();
    assert!(bytes() == bytes());
}

/// Nothing says that packages look like those of the registry.
#[test]
#[ignore = "takes minutes"]
fn odd_packages() {
    // On a narrow board the rests around two screws are one, and count as one place.
    let some: Vec<_> = common::odd(150).into_iter().filter(|(_, d, _)| d.board.width_mm.min(d.board.height_mm) >= 20.0).collect();
    let refused = try_out("jig-odd", &some, &["odd"]);
    common::print_refused(&some, &refused);
    assert!(refused.len() < some.len() * 9 / 10);
}

/// Where a large part leaves no place close to a contact for what holds the board against
/// it, the closest place farther away will do. The corners alone would let it bend.
#[test]
fn a_contact_under_a_display_has_something_against_it() {
    let places = "place o at 45mm 30mm; place t at 45mm 30mm; place t bottom; place l at 10mm 12mm";
    let board = format!("size 90mm x 60mm; corner 2mm; thickness 0.8mm; screws \"M3\" inset 4mm; {places}");
    let d = common::device("o: Oled096; t: TestPoint; l: Led(red)", &board, "");
    let l = Layout { placements: d.real_parts().map(|p| nihilo_geom::place::fixed(&d, p.0).unwrap()).collect(), ..Layout::default() };
    let mut plan = plan(&d, &l);
    plan.probes.retain(|p| p.at_mm == (45.0, 30.0));
    let solids = jig(&d, &l, &plan).unwrap();
    let clamp = solids.iter().find(|s| s.name == "jig-clamp").unwrap();
    let presses = clamp.section(0.05);
    let near = presses.iter().map(nihilo_geom::exact::Area::bounds).map(|b| {
        let (x, y) = ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0);
        (x - 45.0).hypot(y - 30.0)
    });
    let near = near.fold(f64::INFINITY, f64::min);
    assert!(near < 20.0, "nothing presses closer than {near:.1} mm to the contact");
    let dir = Dir::new("jig-display");
    let found = common::referee("jig.py", &[hand_over(dir.0.join("all"), &d, &l, &plan, &solids)]).unwrap_or_default();
    assert!(found.iter().all(|f| f["wrong"] == serde_json::json!([])), "{found:#?}");
}

/// Boards much longer than wide and without screws: one pillar is close to both corners of
/// an end there, but two of them hold no more than a line.
#[test]
fn a_strip_without_screws_is_held() {
    let some = [(60, 12), (70, 10), (90, 10), (45, 9), (48, 16)].map(|(w, h)| {
        let button = format!("place sw at {}mm {}mm", w / 4, h / 2);
        let points = format!("place t at {}mm {}mm; place s at {}mm {}mm; place s bottom", w / 2, h / 2, w / 2 + 6, h / 2);
        let d = device("sw: Button; t: TestPoint; s: TestPoint", &format!("size {w}mm x {h}mm; corner 1mm; {button}; {points}"), "");
        let (name, d, l) = placed(&format!("strip {w} by {h}"), &d, 0).expect("there is room");
        (name, d, l)
    });
    let refused = try_out("jig-strips", &some, &["strip"]);
    assert!(refused.is_empty(), "{refused:?}");
}

/// Three places below the board and three above it are not enough when only two of them
/// face each other: contacts push from both sides.
#[test]
fn a_board_held_from_one_side_only_tilts() {
    let parts = "h: Header4; a: Button; g: Header4; b: Button; c: Button; e: Sht40; x: Ws2812b; s: TestPoint; t: TestPoint";
    let places = "place h at 22.25mm 10.85mm; place a at 15.25mm 4.8mm rot 270deg; place g at 11.9mm 16.95mm rot 90deg; place g bottom; \
                  place b at 10.55mm 5.85mm rot 90deg; place b bottom; place c at 9.25mm 11.8mm; place e at 1.9mm 9.4mm rot 90deg; \
                  place x at 9.25mm 4.4mm rot 90deg; place s at 2.05mm 4.8mm; place s bottom; place t at 2.35mm 2.25mm";
    let board = format!("size 26mm x 19mm; corner 1mm; thickness 1mm; hole \"M2.5\" at 15.75mm 11.7mm; {places}");
    let d = common::device(parts, &board, "");
    let l = Layout { placements: d.real_parts().map(|p| nihilo_geom::place::fixed(&d, p.0).unwrap()).collect(), ..Layout::default() };
    let Err(refused) = jig(&d, &l, &plan(&d, &l)) else { panic!("only two places are free on both sides") };
    assert!(refused.0.iter().any(|x| x.code == "M002" && x.message.contains("the board would tilt")), "{refused:?}");
}

/// The ring around a receptacle is round, what is kept free around the lead of a part is
/// square: beside its corner the receptacle has to stand as deep as beside its sides.
#[test]
fn a_contact_stands_beside_the_corner_of_a_lead() {
    for step in 0..24 {
        // The screw hole of the display at 18.35 mm 15.1 mm counts as a lead 2.5 mm wide.
        let (sin, cos) = (15.0 * f64::from(step % 6 + 1) - 7.5).to_radians().sin_cos();
        let gap = 1.82 + 0.05 * f64::from(step / 6);
        let (x, y) = (18.35 + 1.25 + gap * cos, 15.1 - 1.25 - gap * sin);
        let places = format!("place o at 30mm 27mm; place t at {x:.4}mm {y:.4}mm; place t bottom");
        let board = format!("size 60mm x 50mm; corner 3mm; screws \"M2.5\" inset 3.5mm; {places}");
        let d = common::device("o: Oled096; t: TestPoint", &board, "");
        let fixed = d.real_parts().map(|(id, _)| nihilo_geom::place::fixed(&d, id).expect("both have their place"));
        let l = Layout { placements: fixed.collect(), ..Layout::default() };
        let mut plan = plan(&d, &l);
        plan.probes.retain(|p| p.from_below && p.at_mm.1 < 20.0);
        assert_eq!(plan.probes.len(), 1);
        assert_eq!(nihilo_mech::obstacle(&d, &l, &plan.probes[0]), None, "{gap:.2} at {x:.2} {y:.2}");
        let made = jig(&d, &l, &plan);
        assert!(made.is_ok(), "{gap:.2} at {x:.2} {y:.2}: {made:?}");
    }
}

/// What `obstacle` lets stand is not refused when the jig is made: both measure the same. Contacts are thrown onto all kinds of
/// boards, a dozen on each, as close to something as they may stand.
#[test]
fn a_contact_that_may_stand_is_never_in_the_way() {
    let seeds = std::env::var("NIHILO_THROWS").map_or(2, |n| n.parse().unwrap());
    let (mut tried, mut contacts, mut wrong, mut other) = (0, 0, Vec::new(), Vec::new());
    for (name, d) in devices() {
        for seed in 100..100 + seeds {
            let Some((name, d, l)) = placed(name, &d, seed) else { continue };
            let mut random = common::Random::new(seed);
            let mut chosen: Vec<Probe> = Vec::new();
            for k in 0..2000 {
                let at_mm = (random.within(0.0, d.board.width_mm), random.within(0.0, d.board.height_mm));
                let far = |c: &Probe| (c.at_mm.0 - at_mm.0).hypot(c.at_mm.1 - at_mm.1) >= 5.0;
                let there =
                    |x: f64, y: f64| Probe { name: format!("P{k}"), net: 0, at_mm: (at_mm.0 + x, at_mm.1 + y), from_below: k % 4 != 0 };
                let may = |p: &Probe| nihilo_mech::obstacle(&d, &l, p).is_none();
                let at_the_limit = || [(0.05, 0.0), (-0.05, 0.0), (0.0, 0.05), (0.0, -0.05)].iter().any(|(x, y)| !may(&there(*x, *y)));
                if chosen.len() < 12 && chosen.iter().all(far) && may(&there(0.0, 0.0)) && at_the_limit() {
                    chosen.push(there(0.0, 0.0));
                }
            }
            (tried, contacts) = (tried + 1, contacts + chosen.len());
            let plan = TestPlan { probes: chosen, ..TestPlan::default() };
            if let Err(e) = jig(&d, &l, &plan) {
                let (place, rest): (Vec<_>, Vec<_>) = e.0.iter().partition(|x| x.message.contains("need the same place"));
                wrong.extend(place.iter().map(|x| format!("{name}: {}", x.message)));
                other.extend(rest.iter().map(|x| format!("{name}: {}", x.message)));
            }
        }
    }
    println!("{tried} boards, {contacts} contacts; for other reasons: {other:#?}");
    assert!(tried > 40 && contacts > 200, "{tried} {contacts}");
    assert!(wrong.is_empty(), "{wrong:#?}");
}
