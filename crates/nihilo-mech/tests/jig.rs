mod common;

use common::{Dir, describe, devices_with, follow, scatter, sentinel, write};
use nihilo_geom::exact::{circle, rounded_rect};
use nihilo_ir::{Design, Diags, Layer, Layout, PadKind, PartClass, Probe, TestPlan};
use nihilo_mech::jig;
use std::path::PathBuf;

/// A contact for every test point, and for the leads of connectors that come through
/// the board.
fn plan(d: &Design, l: &Layout) -> TestPlan {
    let mut plan = TestPlan::default();
    for p in &l.placements {
        let round = |q: &&nihilo_ir::Pad| q.kind == PadKind::Tht && q.drill.is_some_and(|(a, b)| a == b);
        let below = p.layer == Layer::Bottom;
        let mut add = |at_mm, from_below| {
            let name = format!("P{}", plan.probes.len() + 1);
            plan.probes.push(Probe { name, net: 0, at_mm, from_below });
        };
        match d.def(p.part).class {
            PartClass::TestPoint => add((p.x_mm, p.y_mm), below),
            PartClass::Connector => d.footprint(p.part).pads.iter().filter(round).for_each(|q| add(p.apply((q.x, q.y)), !below)),
            _ => {}
        }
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

fn placed(name: &str, d: &Design, seed: u64) -> Option<(String, Design, Layout)> {
    Some((format!("{name} {seed}"), d.clone(), scatter(d, seed)?))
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

/// A referee that finds nothing wrong with broken parts would be worth nothing.
#[test]
fn the_referee_sees_faults() {
    let (_, d) = devices().into_iter().find(|d| d.0 == "tiny").unwrap();
    let l = scatter(&d, 0).unwrap();
    let plan = plan(&d, &l);
    let contact = plan.probes.iter().find(|p| p.from_below).unwrap().at_mm;
    let button = (11.0, 5.0);
    // The part, whether something is put there or taken away, from and to in z, where.
    let faults = [
        ("loose", "jig-bed", false, (-1.6, 5.0), rounded_rect((-0.7, -0.7), (22.7, 16.7), 0.0), "the board lies loose"),
        ("bump", "jig-clamp", true, (1.0, 6.0), circle(button, 1.0), "sw and jig-clamp share"),
        ("hole", "jig-bed", false, (-20.0, 0.0), circle(contact, 1.1), "is too wide"),
        // What keeps the button out of the clamp when the board lies turned.
        ("turned", "jig-clamp", false, (0.0, 2.0), rounded_rect((6.5, 7.5), (15.5, 15.5), 0.0), "goes in turned by 180"),
    ];
    let dir = Dir::new("jig-faults");
    let cases = faults.clone().map(|(name, part, more, (from, to), area, _)| {
        let mut solids = jig(&d, &l, &plan).unwrap();
        let s = solids.iter_mut().find(|s| s.name == part).unwrap();
        if more {
            s.add(from, to, &[area])
        } else {
            s.cut(from, to, &[area])
        }
        hand_over(dir.0.join(name), &d, &l, &plan, &solids)
    });
    let found = common::referee("jig.py", &cases).unwrap_or_default();
    for (f, (name, .., says)) in found.iter().zip(faults) {
        assert!(f["wrong"].to_string().contains(says), "{name}: {f:#}");
    }
}

/// All devices before the referee, in ten placements; `NIHILO_SEED` picks one of them,
/// `NIHILO_ONLY` one device.
#[test]
#[ignore = "takes minutes"]
fn campaign() {
    let seeds = std::env::var("NIHILO_SEED").map_or(1..=10, |n| n.parse().map(|n| n..=n).unwrap());
    let only = std::env::var("NIHILO_ONLY").unwrap_or_default();
    let all = devices().into_iter().chain([("sentinel", sentinel())]).filter(|(name, _)| name.contains(&only));
    let some: Vec<_> = all.flat_map(|(name, d)| seeds.clone().filter_map(move |seed| placed(name, &d, seed))).collect();
    let refused = try_out("jig-campaign", &some, &[""]);
    refused.iter().for_each(|(name, e)| println!("refused: {name}: {}", e.render(&Default::default())));
    println!("{} devices, {} refused", some.len(), refused.len());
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
        ("t: TestPoint; o: Oled096", format!("{three}; place o at 28mm 17mm; place t at 22mm 14mm"), (28.0, 17.0), "P1 is under o", ""),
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
            "t: TestPoint; u: UsbC",
            format!("{three}; place t at 25mm 18mm; place u at 25mm 3mm rot 30deg"),
            (0.0, 0.0),
            "the plug of u comes at a slant",
            "place u edge bottom at 25mm; place t at 25mm 18mm",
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
