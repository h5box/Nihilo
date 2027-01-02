mod common;

use common::{Dir, Random, describe, follow, placed, scatter, sentinel, write};
use nihilo_geom::exact::{circle, rounded_rect};
use nihilo_ir::{Design, Diags, Face, Layout, Opening, Polygon};
use nihilo_mech::{Enclosure, enclosure};
use std::path::PathBuf;

/// Diameter and height of the head that the screws are bought with.
fn head(thread: f64) -> (f64, f64) {
    [(2.0, (3.5, 1.3)), (2.5, (4.7, 1.5)), (3.0, (5.7, 1.65))].into_iter().find(|h| h.0 == thread).unwrap().1
}

fn hand_over(dir: PathBuf, d: &Design, l: &Layout, e: &Enclosure) -> PathBuf {
    let mut about = describe(d, l);
    let s = e.screws;
    about["screws"] = serde_json::json!({ "count": s.count, "thread": s.thread_mm, "length": s.length_mm, "head": head(s.thread_mm) });
    // Plungers stand on the end that touches the button.
    let below: Vec<_> = l.placements.iter().filter(|p| p.face == Face::Bottom).map(|p| &d.parts[p.part].refdes).collect();
    let presses = |name: &str| name.split('-').nth(1).is_some_and(|part| below.iter().any(|b| *b == part));
    let turned = |n: &String| presses(n) || n.starts_with("lid-door");
    about["upside_down"] = e.printed().map(|p| p.name.clone()).filter(turned).collect();
    if let Some(s) = e.door_screws {
        about["door_screws"] = serde_json::json!({ "thread": s.thread_mm, "length": s.length_mm, "head": head(s.thread_mm) });
    }
    write(&dir, about, &e.printed().collect::<Vec<_>>());
    dir
}

/// Closes a case around every device and returns what was refused. The referee, who
/// takes his time, takes those apart again whose names begin like one of `closely`.
fn try_out(name: &str, devices: &[(String, Design, Layout)], closely: &[&str]) -> Vec<(String, Diags)> {
    let dir = Dir::new(name);
    let (mut cases, mut refused) = (Vec::new(), Vec::new());
    for (name, d, l) in devices {
        match enclosure(d, l).map(|e| e.expect("every device here has an enclosure")) {
            Ok(e) if closely.iter().any(|c| name.starts_with(c)) => cases.push(hand_over(dir.0.join(name.replace(' ', "-")), d, l, &e)),
            Ok(_) => {}
            Err(e) => refused.push((name.clone(), e)),
        }
    }
    let found = common::referee("enclosure.py", &cases).unwrap_or_default();
    found.iter().for_each(|f| println!("{f}"));
    let wrong: Vec<String> = found.iter().filter(|f| f["wrong"] != serde_json::json!([])).map(|f| format!("{:#}", f)).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    refused
}

#[test]
fn the_sample_closes() {
    let d = sentinel();
    let some: Vec<_> = (0..3).map(|seed| placed("sentinel", &d, seed).expect("there is room")).collect();
    let refused = try_out("sample", &some, &["sentinel 0"]);
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn all_kinds_of_devices_close() {
    let some: Vec<_> = common::devices().iter().map(|(name, d)| placed(name, d, 0).expect("there is room")).collect();
    assert!(some.len() > 20);
    let refused = try_out("devices", &some, &["socket on the solder side", "parts below", "two displays", "low lid"]);
    assert!(refused.is_empty(), "{refused:?}");
}

/// A referee that finds nothing wrong with broken parts would be worth nothing.
#[test]
fn the_referee_sees_faults() {
    let (_, d) = common::devices().into_iter().find(|d| d.0 == "tiny").unwrap();
    let l = scatter(&d, 0).unwrap();
    let mut e = enclosure(&d, &l).unwrap().unwrap();
    e.base.cut(-4.0, 0.0, &[rounded_rect((8.0, -1.9), (14.0, 1.0), 0.0)]);
    e.base.add(-3.0, -1.0, &[rounded_rect((-1.0, 6.0), (0.3, 9.0), 0.0)]);
    e.lid.cut(0.0, 5.0, &[circle((2.5, 2.5), 1.0)]);
    let dir = Dir::new("faults");
    let found = common::referee("enclosure.py", &[hand_over(dir.0.join("all"), &d, &l, &e)]).unwrap_or_default();
    for f in &found {
        for says in ["thinner than 0.8", "the board and base share", "the screw holds in only 0.00 mm"] {
            assert!(f["wrong"].to_string().contains(says), "{says}, not {f:#}");
        }
    }
}

/// All devices before the referee; [`common::campaign`] says how to pick some of them.
#[test]
#[ignore = "takes minutes"]
fn campaign() {
    let some = common::campaign(common::devices());
    let refused = try_out("campaign", &some, &[""]);
    common::print_refused(&some, &refused);
}

/// Cases of random sizes around all devices. What is wrong with the sizes is said
/// with other sizes, those are right, and what closes then does so for the referee, too.
#[test]
#[ignore = "takes minutes"]
fn any_sizes() {
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    let (mut wrong, mut fit) = (Vec::new(), Vec::new());
    for (name, mut d, mut l) in common::campaign(common::devices()) {
        let mut r = Random::new(name.bytes().fold(0, |sum, b| sum * 31 % 1_000_003 + u64::from(b)));
        let e = d.enclosure.as_mut().unwrap();
        (e.wall_mm, e.gap_mm, e.corner_mm) = (r.within(0.6, 3.0), r.within(0.0, 1.5), r.within(0.0, 10.0));
        (e.above_mm, e.below_mm) = (r.within(0.0, 6.0), r.within(0.0, 8.0));
        let first = format!("{e:?}");
        let mut said = String::new();
        let mut turns = 0;
        while let Err(e) = enclosure(&d, &l) {
            for x in &e.0 {
                said += &format!("  {}\n    {}\n", x.message, x.help.as_deref().unwrap());
                let general =
                    x.message.split(' ').filter(|w| !w.contains(|c: char| c.is_ascii_digit()) && d.parts.iter().all(|p| p.path != *w));
                *counts.entry(general.collect::<Vec<_>>().join(" ")).or_default() += 1;
            }
            // Where a part has to go is another question.
            let sizes: Vec<_> = e.0.iter().filter_map(|x| x.help.as_deref().filter(|h| h.starts_with("write `"))).collect();
            sizes.iter().for_each(|h| follow(h, &mut d, &mut l, (0.0, 0.0)));
            turns += 1;
            if sizes.is_empty() || turns > 6 {
                break;
            }
        }
        if enclosure(&d, &l).is_ok() {
            fit.push((name.clone(), d.clone(), l.clone()));
        }
        if turns > 4 || said.contains("a little") || said.contains("need the same place") || said.contains("`wall` in") {
            wrong.push(format!("{name}: {first}\n{said}"));
        }
    }
    counts.iter().for_each(|(message, n)| println!("{n:5} {message}"));
    println!("{} fit", fit.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(try_out("sizes", &fit, &[""]).is_empty());
}

/// Where the screw is that a message is about.
fn screw_in(message: &str) -> Option<(f64, f64)> {
    let mut words = message.split_once("screw post at ")?.1.split(' ');
    Some((words.next()?.parse().ok()?, words.nth(1)?.parse().ok()?))
}

/// Everything that cannot be made is refused, and what the help says helps.
#[test]
fn a_refusal_says_what_to_do() {
    let screws = "size 40mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm";
    let (screw, middle) = ((3.5, 3.5), (20.0, 15.0));
    // Parts, board, enclosure, where to move away from, what the message says.
    let cases = [
        (
            "u: UsbC",
            "hole \"M2.5\" at 16mm 1.9mm; place u edge bottom at 23.9mm",
            "",
            (16.0, 3.185),
            "plug of u would cut through the screw post at 16.0 mm 1.9 mm",
        ),
        ("u: UsbC", "place u edge left at 9.5mm", "", screw, "stands where the screw post at 3.5 mm 3.5 mm goes"),
        ("o: Oled096", "place o at 16mm 15mm", "", screw, "o stands where the screw post at 3.5 mm 3.5 mm goes"),
        ("b: Button", "place b at 5.5mm 7.2mm", "", screw, "opening for b would cut through the screw post"),
        ("h: Header4", "place h at 40.3mm 15mm", "", (49.0, 15.0), "opening for h would break through the edge of the case"),
        ("u: UsbC", "place u edge bottom at 20mm", "wall 8.3mm; corner 6mm", middle, "8.2 mm deep"),
        ("u: UsbC", "place u edge bottom at 20mm", "above 0.4mm", middle, "plug of u reaches 0.4 mm too far"),
        ("u: UsbC", "place u edge bottom at 20mm; place u bottom", "below 3.5mm", middle, "plug of u reaches"),
        (
            "u: UsbC",
            "place u edge bottom at 20mm; place u bottom",
            "below 4.5mm; ears 24mm bottom",
            middle,
            "a hole of 24 mm in the ears is too large",
        ),
        ("u: UsbC", "place u edge bottom at 6.7mm; place u bottom", "below 4.5mm; ears 3.4mm bottom", middle, "would hit an ear"),
        ("u: UsbC", "place u at 20mm 12mm", "", (20.0, 40.0), "would hit the board"),
        ("u: UsbC", "place u edge bottom at 4.5mm", "", (-1000.0, 3.0), "plug of u would break the corner of the case"),
        (
            "u: UsbC; h: Header4",
            "place u edge bottom at 20mm; place h at 20mm 1mm rot 90deg",
            "",
            (20.0, 0.0),
            "h stands in the way of the plug of u",
        ),
        (
            "a: UsbC; b: UsbC",
            "place a edge bottom at 13.8mm; place b edge bottom at 25.6mm",
            "",
            (13.8, 3.0),
            "the plugs of a and b do not fit side by side",
        ),
        (
            "a: Button; b: Button",
            "place a at 16mm 15mm; place b at 20.5mm 15mm",
            "",
            (16.0, 15.0),
            "only 0.5 mm would be left between the openings for a and b",
        ),
        (
            "a: Button; b: Button",
            "place a at 16mm 15mm; place b at 20.9mm 15mm rot 45deg",
            "",
            (16.0, 15.0),
            "beside b there is no room for the collar that keeps the plunger of a in",
        ),
        ("a: Button; h: Header4", "place a at 16mm 15mm; place h at 19.9mm 15mm", "", (19.9, 15.0), "the lid is thinner than 0.8 mm"),
        ("b: Button", "place b at 20mm 15mm", "wall 1.2mm; above 0.5mm; below 4mm", middle, "no room for a plunger between the button b"),
        ("l: Led(red)", "place l at 3.6mm 5.5mm", "", screw, "no way for the light of l"),
        ("e: Sht40", "place e at 1mm 7mm", "", (0.0, 5.0), "no way for the air of e"),
        ("l: Led(red)", "place l at 20mm 15mm", "above 0.4mm", middle, "no M2.5 screw of a usual length holds the lid"),
        ("l: Led(red)", "place l at 20mm 15mm", "below 0.5mm; above 3mm", (0.0, 0.0), "M2.5 screw does not go into a floor of 2 mm"),
        (
            "s: Mlt8530",
            "place s at 11mm 5mm; place s bottom",
            "below 3.6mm",
            middle,
            "s reaches into the ring around the head of the screw at 3.5 mm 3.5 mm",
        ),
        ("l: Led(red)", "place l at 20mm 15mm", "wall 0.5mm", middle, "a wall of 0.5 mm is thinner than a printer makes it"),
        ("l: Led(red)", "place l at 20mm 15mm", "gap 0mm", middle, "with a gap of 0 mm the board gets stuck"),
        ("l: Led(red)", "place l at 20mm 15mm", "above 0mm", middle, "with 0 mm above the parts"),
        ("h: Header4", "place h at 20mm 15mm", "below 1mm; above 4mm", middle, "reach 1.4 mm below the board, the case leaves 1.0 mm"),
        ("l: Led(red)", "place l at 20mm 15mm", "corner 12mm; above 3mm", middle, "with corners of 12 mm the wall gets too thin"),
    ];
    for (parts, board, room, from, says) in cases {
        let mut d = common::device(parts, &format!("{screws}; {board}"), room);
        let fixed = |id| nihilo_geom::place::fixed(&d, id).expect("every part here has its place");
        let mut l = Layout { placements: d.real_parts().map(|(id, _)| fixed(id)).collect(), ..Layout::default() };
        let mut said = String::new();
        let closed = (0..6).any(|_| match enclosure(&d, &l) {
            Ok(_) => true,
            Err(e) => {
                assert!(e.0.iter().all(|x| x.code == "M001" && x.help.is_some()), "{e:?}");
                said += &e.render(&Default::default());
                for x in &e.0 {
                    let from = screw_in(&x.message).unwrap_or(from);
                    follow(x.help.as_deref().unwrap(), &mut d, &mut l, from);
                }
                false
            }
        });
        assert!(closed && said.contains(says), "{says}, not:\n{said}");
    }
    // Nothing but another direction helps here, and nothing but other screws there.
    let others = [
        ("u: UsbC", "place u at 20mm 3mm rot 30deg", "at a slant"),
        ("l: Led(red)", "place l at 20mm 20mm; hole \"M3\" at 20mm 10mm", "one kind of screw, the board has holes for M2.5 and M3"),
        (
            "l: Led(red)",
            "place l at 30mm 20mm; hole \"M2.5\" at 20mm 10mm; hole \"M2.5\" at 20mm 15.5mm",
            "the screws at 20.0 mm 10.0 mm and 20.0 mm 15.5 mm are 5.5 mm apart, their heads need 6.0 mm",
        ),
    ];
    for (part, board, says) in others {
        let d = common::device(part, &format!("{screws}; {board}"), "");
        let l = Layout { placements: vec![nihilo_geom::place::fixed(&d, 0).unwrap()], ..Layout::default() };
        let refused = enclosure(&d, &l).unwrap_err();
        assert!(refused.0[0].message.contains(says), "{refused:?}");
    }
}

/// A part can have several openings of a kind, and each is in its own place.
#[test]
fn every_opening_of_a_part_counts() {
    let places = "place e at 12mm 12mm; place b at 12mm 36mm; place l at 40mm 12mm; place s at 42mm 36mm";
    let board = format!("size 70mm x 48mm; corner 2mm; screws \"M2.5\" inset 3.5mm; {places}");
    let mut d = common::device("e: Sht40; b: Button; l: Led(red); s: Mlt8530", &board, "");
    for def in &mut d.defs {
        let second = |o: &Opening| Opening { at_mm: (o.at_mm.0 + 12.0, o.at_mm.1, o.at_mm.2), ..*o };
        let more: Vec<Opening> = def.body.openings.iter().map(second).collect();
        def.body.openings.extend(more);
    }
    let l = Layout { placements: d.real_parts().map(|p| nihilo_geom::place::fixed(&d, p.0).unwrap()).collect(), ..Layout::default() };
    let e = enclosure(&d, &l).unwrap().unwrap();
    let outside = e.lid.bounds().unwrap().1[2];
    let lid: Vec<Polygon> = e.lid.section(outside - 0.5).iter().map(Polygon::from).collect();
    for p in &l.placements {
        for o in &d.body(p.part).openings {
            let all = [Polygon::from(&circle(p.apply((o.at_mm.0, o.at_mm.1)), o.size_mm.0.min(o.size_mm.1) / 2.0))];
            let open = nihilo_geom::area(&nihilo_geom::subtract(&all, &lid)) / nihilo_geom::area(&all);
            assert!(open > 0.15, "{:?} of {} at {:?}: {open:.2}", o.kind, d.parts[p.part].path, o.at_mm);
        }
    }
    assert_eq!(e.plungers.iter().map(|p| &*p.name).collect::<Vec<_>>(), ["button-SW1", "button-SW1-2"]);
    let dir = Dir::new("twice");
    let found = common::referee("enclosure.py", &[hand_over(dir.0.join("all"), &d, &l, &e)]).unwrap_or_default();
    assert!(found.iter().all(|f| f["wrong"] == serde_json::json!([])), "{found:#?}");
}

/// Under a high lid, what the sounder says stays inside.
#[test]
fn a_sounder_far_below_its_holes() {
    let said = |case: &str| {
        let d = common::device("s: Mlt8530", "size 40mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place s at 20mm 15mm", case);
        let l = Layout { placements: d.real_parts().map(|p| nihilo_geom::place::fixed(&d, p.0).unwrap()).collect(), ..Layout::default() };
        (enclosure(&d, &l).unwrap().unwrap().notes, nihilo_geom::plunger::inside(&d, false).unwrap())
    };
    assert!(said("above 0.8mm").0.0.is_empty());
    let (notes, above) = said("above 6mm");
    // 3.3 mm is where its package puts the opening, 7 mm wide.
    let deep = above - 3.3;
    let [note] = &notes.0[..] else { panic!("{notes:?}") };
    let ring = format!("{:.0} mm² lead into the case", std::f64::consts::PI * 7.0 * deep);
    assert!(note.code == "M012" && note.message.contains(&format!("{deep:.1} mm away")) && note.message.contains(&ring), "{note:?}");
}

/// However deep the case is, a screw of a usual length holds its lid, if need be with the
/// head deeper in the floor. A part beside it can be in the way of that, but the case does
/// not run into the part.
#[test]
fn a_screw_fits_every_depth() {
    let mut deeper = 0;
    for k in 0..56 {
        let (below, beside) = (4.25 + 0.25 * f64::from(k / 2), k % 2 == 1);
        let (parts, places) =
            if beside { ("l: Led(red); s: Mlt8530", "; place s at 11mm 5mm; place s bottom") } else { ("l: Led(red)", "") };
        let board = format!("size 40mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place l at 20mm 15mm{places}");
        let d = common::device(parts, &board, &format!("below {below}mm; above 2.4mm"));
        let l = Layout { placements: d.real_parts().map(|p| nihilo_geom::place::fixed(&d, p.0).unwrap()).collect(), ..Layout::default() };
        let e = match enclosure(&d, &l) {
            Ok(e) => e.unwrap(),
            Err(e) if beside && e.0[0].message.starts_with("no M2.5 screw") => continue,
            Err(e) => panic!("{below}: {e:?}"),
        };
        let (floor, top) = (e.base.bounds().unwrap().0[2], e.lid.bounds().unwrap().1[2]);
        let is_solid = |x: f64, y: f64, z: f64| {
            let here: Vec<_> = e.base.section(z).iter().map(Polygon::from).collect();
            nihilo_geom::contains(&here, (3.5 + x, 3.5 + y))
        };
        // The head bears on the first plastic above it.
        let heights = || (0..).map(|k| floor + 0.05 * f64::from(k));
        let seat = heights().take(400).find(|z| is_solid(2.0, 0.0, z + 0.01)).unwrap();
        let tip = seat + e.screws.length_mm;
        assert!(tip >= 0.4 + 2.5 - 1e-9 && tip <= top - 1.0 + 1e-9, "{below}: from {seat:.2} to {tip:.2} of {top:.2}");
        let around = |z: f64| [2.7, 3.3].iter().all(|r| [(*r, 0.0), (-r, 0.0), (0.0, *r), (0.0, -r)].iter().all(|p| is_solid(p.0, p.1, z)));
        assert!(heights().take_while(|z| *z < seat).all(|z| around(z + 0.01)), "{below}: the wall around the head has a hole");
        deeper += usize::from(seat > floor + 1.55);
    }
    assert!(deeper > 20, "{deeper}");
}

/// However close a button is to a screw, on whichever side: either that is refused, or
/// the plunger has a little air around it.
#[test]
fn a_plunger_keeps_off_the_screws() {
    let mut closed = 0;
    for k in 0..24 {
        let (x, side) = (8.7 + 0.15 * f64::from(k / 2), if k % 2 == 0 { "" } else { "; place b bottom" });
        let board = format!("size 40mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place b at {x:.2}mm 3.6mm{side}");
        let d = common::device("b: Button", &board, "below 4mm; above 2.4mm");
        let l = Layout { placements: vec![nihilo_geom::place::fixed(&d, 0).unwrap()], ..Layout::default() };
        let Ok(e) = enclosure(&d, &l).map(Option::unwrap) else { continue };
        closed += 1;
        let half = if k % 2 == 0 { &e.lid } else { &e.base };
        let (low, high) = e.plungers[0].bounds().unwrap();
        for i in 0..((high[2] - low[2]) / 0.1) as i32 {
            let z = low[2] + 0.05 + 0.1 * f64::from(i);
            let around: Vec<_> = e.plungers[0].section(z).iter().map(Polygon::from).collect();
            let case: Vec<_> = half.section(z).iter().map(Polygon::from).collect();
            let shared = nihilo_geom::area(&nihilo_geom::intersect(&nihilo_geom::grow(&around, 0.09), &case));
            assert!(shared < 1e-3, "{x}{side}: {shared:.3} mm2 at {z:.2}");
        }
    }
    assert!(closed > 8, "{closed}");
}

/// What the sample takes, in time and in bytes.
#[test]
#[ignore = "only prints"]
fn speed() {
    let d = sentinel();
    let l = scatter(&d, 1).unwrap();
    let start = std::time::Instant::now();
    let e = enclosure(&d, &l).unwrap().unwrap();
    let solids = start.elapsed();
    let bytes: usize = e.printed().map(|s| s.step().len() + s.stl().len()).sum();
    println!("solids after {solids:.0?}, files after {:.0?}, {} kB in all", start.elapsed(), bytes / 1000);
}

/// With one ear on a short side and two on a long one, beside plugs, on sharp corners and all around.
#[test]
fn ears_hold_the_case() {
    let screws = "corner 2mm; screws \"M2.5\" inset 3.5mm";
    let some = [
        ("short", "sw: Button", "size 24mm x 20mm", "ears 4.5mm"),
        ("long", "u: UsbC; e: Sht40", "size 56mm x 24mm; place u edge bottom at 28mm", "ears 3.4mm top bottom; corner 5mm"),
        ("around", "u: UsbC", "size 40mm x 34mm; place u edge left at 17mm", "ears 5.5mm left right top bottom; wall 4mm; corner 0mm"),
        ("below", "u: UsbC", "size 36mm x 34mm; place u edge right at 17mm; place u bottom", "ears 3.4mm; below 5.5mm; above 2mm"),
    ];
    let devices: Vec<_> = (some.iter())
        .map(|(name, parts, board, case)| {
            let d = common::device(parts, &format!("{screws}; {board}"), case);
            // The size that `check` tells is that of the case with its ears.
            let l = scatter(&d, 0).expect("there is room");
            let e = enclosure(&d, &l).unwrap_or_else(|e| panic!("{name}: {e:?}")).unwrap();
            let (low, high) = e.base.bounds().unwrap();
            let size = d.size_mm();
            assert!((high[0] - low[0] - size.0).abs() < 1e-6 && (high[1] - low[1] - size.1).abs() < 1e-6, "{name}: {size:?}");
            (name.to_string(), d, l)
        })
        .collect();
    assert!(try_out("ears", &devices, &[""]).is_empty());
}

/// The limit for the size is held against what a caliper finds, button and all.
#[test]
fn the_size_is_that_of_the_closed_case() {
    let d = sentinel();
    let e = enclosure(&d, &scatter(&d, 1).unwrap()).unwrap().unwrap();
    let ends: Vec<_> = e.printed().map(|s| s.bounds().unwrap()).collect();
    let across = [0, 1, 2].map(|k| {
        let (low, high) = ends.iter().fold((f64::MAX, f64::MIN), |(low, high), e| (low.min(e.0[k]), high.max(e.1[k])));
        high - low
    });
    let (size, lid) = (d.size_mm(), d.outer_mm().unwrap());
    assert!([size.0, size.1, size.2].iter().zip(across).all(|(said, found)| (said - found).abs() < 1e-6), "{size:?}, but {across:?}");
    assert_eq!(size.2 - lid.2, 1.0, "a plunger stands out");
}

/// The shafts of three knobs, drawn here from the documents of their makers: Alps, EC11E with push-on switch, drawing 5; Bourns, PEC11R, pages 2
/// and 3. They go through the lid and meet nothing that is printed, and the size is that up to their tips.
#[test]
fn a_shaft_comes_out_of_the_lid() {
    // Diameter of the shaft and its end above the board, diameter of the bush and its end.
    let knobs = [
        ("Knob", (6.0, 24.5), (7.0, 11.5)),
        ("Pec11r(mpn: \"PEC11R-4215F-S0024\")", (6.0, 21.5), (7.0, 11.5)),
        ("Pec11r(mpn: \"PEC11R-4220F-S0024\")", (6.0, 26.5), (7.0, 13.5)),
    ];
    let board = "size 40mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place k at 20mm 15mm";
    for (knob, shaft, bush) in knobs {
        let d = common::device(&format!("k: {knob}"), board, "wall 2mm; below 4mm");
        let l = scatter(&d, 1).unwrap();
        let e = enclosure(&d, &l).unwrap().unwrap();
        let k = d.part_by_path("k").unwrap();
        // The lugs of both stand on a line through the shaft.
        let lug = d.footprint(k).pads.iter().find(|p| p.drill.is_some_and(|(w, h)| w != h)).unwrap();
        let at = l.placement(k).unwrap().apply((0.0, lug.y));
        for s in e.printed() {
            for (wide, end) in [shaft, bush] {
                let mut left = s.clone();
                left.cut(0.0, end, &[circle(at, wide / 2.0)]);
                assert!((left.volume() - s.volume()).abs() < 1e-6, "{knob}: {} is in the way of what is {wide} mm wide", s.name);
            }
        }
        assert_eq!(e.printed().count(), 2, "{knob}: nothing is to be printed for it");
        let high = 2.0 + 4.0 + 1.6 + shaft.1;
        assert!((d.size_mm().2 - high).abs() < 1e-6, "{knob}: {} mm high, and not {high}", d.size_mm().2);
    }
}

/// Where a shaft ends inside, nobody can turn it; on the solder side it goes through the floor; without a case it is the height all the same.
#[test]
fn a_shaft_has_to_end_outside() {
    let knob = "k: Pec11r(mpn: \"PEC11R-4215F-S0024\")";
    let board = |side: &str| format!("size 40mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place k at 20mm 15mm{side}");
    let made = |side: &str, case: &str| {
        let d = common::device(knob, &board(side), case);
        let l = scatter(&d, 1).unwrap();
        let made = enclosure(&d, &l).map(|e| e.unwrap()).map_err(|diags| diags.render(&Default::default()));
        (d.size_mm().2, made)
    };
    // The tip is 21.5 mm above the board, the body 6.5 mm high: the outside of a lid 2 mm thick is at 20.5 and at 23 mm.
    assert!(made("", "wall 2mm; above 12mm").1.is_ok());
    let short = made("", "wall 2mm; above 14.5mm").1.unwrap_err();
    assert!(short.contains("the shaft of k ends 1.5 mm below the outside of the lid: nobody can turn it"), "{short}");
    // Floor: 7 mm and 2 mm below the board, so that 12.5 mm of the shaft stand out under it.
    let (high, e) = made("; place k bottom", "wall 2mm; below 7mm; above 4mm");
    let e = e.unwrap();
    for s in e.printed() {
        let mut left = s.clone();
        left.cut(-1.6 - 21.5, -1.6, &[circle((20.0, 15.0), 3.0)]);
        assert!((left.volume() - s.volume()).abs() < 1e-6, "{} is in the way", s.name);
    }
    // Its leads are 3.7 mm long, and above them are the 4 mm and the lid.
    let leads = 3.7 - 1.6;
    assert!((high - (2.0 + 4.0 + leads + 1.6 + 21.5)).abs() < 1e-6, "{high}");
    let short = made("; place k bottom", "wall 2mm; below 21mm; above 4mm").1.unwrap_err();
    assert!(short.contains("1.5 mm below the outside of the floor"), "{short}");
    for side in ["", "; place k bottom"] {
        let mut bare = common::device(knob, &board(side), "");
        bare.enclosure = None;
        assert!((bare.size_mm().2 - (21.5 + 1.6 + leads)).abs() < 1e-6, "{side}: {}", bare.size_mm().2);
    }
}

/// `opens` makes the hole above one lamp larger, and that of its twin stays.
#[test]
fn a_larger_opening_above_one_lamp() {
    let device = |case: &str| {
        let mut project = nihilo_lang::Project::detached();
        let lamps = "V -- ra: Res(1k) -- a: Led(green) -- GND\nV -- rb: Res(1k) -- b: Led(green) -- GND";
        let board = "size 50mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place a at 15mm 15mm; place b at 35mm 15mm";
        let source = format!(
            "use passive\nuse led/indicator\ndevice T {{\nnet V 3.3V\nnet GND ground\n{lamps}\nboard {{ {board} }}\nenclosure {{ {case} }}\n}}\n"
        );
        project.overlay.insert("hw/main.nhl".into(), source);
        common::compile(&project)
    };
    let volume = |case: &str| {
        let d = device(case);
        let l = scatter(&d, 1).unwrap();
        enclosure(&d, &l).unwrap().unwrap().lid.volume()
    };
    let wall = 2.0;
    let more = volume("above 2mm; wall 2mm") - volume("above 2mm; wall 2mm; opens a 8mm");
    let theirs = std::f64::consts::PI / 4.0 * (8.0 * 8.0 - 2.0 * 2.0) * wall;
    // Circles have corners.
    assert!((more / theirs - 1.0).abs() < 0.01, "{more} mm3, by hand {theirs}");
}

/// A real module whose antenna hangs 5.4 mm over the edge: inside if the case has room, outside if somebody wants it, and in
/// any case the size is what a caliper finds.
#[test]
fn an_antenna_out_of_the_wall_is_told() {
    let device = |case: &str| {
        let mut project = nihilo_lang::Project::detached();
        let parts = "radio: EspAtC3Mini1(1)\nradio.3V3 -- V3V3\nradio.GND -- GND\nV3V3 -- a: Res(10k) -- radio.EN\nV3V3 -- b: Res(10k) -- radio.IO8";
        let board = "size 60mm x 40mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place radio edge right at 20mm";
        let source = format!(
            "use passive\nuse radio/esp-at\ndevice T {{\nnet V3V3 3.3V\nnet GND ground\n{parts}\nboard {{ {board} }}\nenclosure {{ {case} }}\n}}\n"
        );
        project.overlay.insert("hw/main.nhl".into(), source);
        common::compile(&project)
    };
    let refused = device("wall 1.6mm");
    let found = enclosure(&refused, &scatter(&refused, 1).unwrap()).unwrap_err();
    let [d] = &found.0[..] else { panic!("{found:?}") };
    // Figure 11-3 of the datasheet: 11.0 mm from the middle of the pads to the end, the edge of the board 5.6 mm from it.
    assert!(d.code == "M001" && d.subject == ["radio"] && d.message.contains("3.4 mm out of the right wall"), "{d:?}");
    assert!(d.help.as_ref().unwrap().contains("gap 5.6mm"), "{d:?}");
    for (case, out) in [("wall 1.6mm; stands-out radio", 3.4), ("wall 1.6mm; gap 5.6mm", 0.0)] {
        let mut d = device(case);
        let l = scatter(&d, 1).unwrap();
        let e = enclosure(&d, &l).unwrap().unwrap();
        let radio = l.placements.iter().find(|p| d.parts[p.part].path == "radio").unwrap();
        let end = radio.apply((0.0, 11.0)).0;
        let (low, high) = e.lid.bounds().unwrap();
        let (across, housed) = (end.max(high[0]) - low[0], high[0] - low[0]);
        assert!((d.size_mm().0 - across).abs() < 1e-6 && (across - housed - out).abs() < 1e-6, "{case}: {across} {housed}");
        let (_, y, z) = d.size_mm();
        d.limits.size_mm = Some((housed, y, z));
        assert_eq!(d.is_too_large(), out > 0.0);
    }
}

/// Every character can be printed, as small as they may be and at any angle.
#[test]
fn every_character_can_be_cut() {
    let letters: Vec<char> = (' '..='~').filter(|c| !c.is_ascii_whitespace() && *c != '"' && *c != '\\').chain("µΩ°±".chars()).collect();
    for (size, rot) in [(4.8, 0), (4.8, 33), (12.0, 90)] {
        let step = size * 1.6;
        let many = (150.0 / step) as usize;
        let one = |(i, c): (usize, &char)| {
            let (x, y) = (15.0 + step * (i % many) as f64, 15.0 + step * (i / many) as f64);
            let half = if i % 2 == 0 { "lid" } else { "base" };
            format!("text \"{c}\" at {x:.2}mm {y:.2}mm size {size}mm rot {rot}deg on {half}")
        };
        let texts: Vec<String> = letters.iter().enumerate().map(one).collect();
        let d = common::device(
            "l: Led(red)",
            "size 180mm x 420mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place l at 172mm 210mm",
            &format!("above 2mm; {}", texts.join("; ")),
        );
        let l = scatter(&d, 1).unwrap();
        enclosure(&d, &l).unwrap_or_else(|e| panic!("{size} {rot}: {e:?}"));
    }
}

/// Words that can be read from outside, and seats that magnets of a usual size go into. The referee prints and closes them.
#[test]
fn words_and_magnets() {
    let board = "size 60mm x 40mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place l at 30mm 30mm";
    let device = |case: &str| common::device("l: Led(red)", board, case);
    let closed = |case: &str| {
        let d = device(case);
        let l = scatter(&d, 1).unwrap();
        (enclosure(&d, &l).map(Option::unwrap), d, l)
    };
    let (bare, ..) = closed("above 2mm");
    let bare = bare.unwrap();
    let marks = "text \"I\" at 20mm 15mm size 10mm; text \"MAX 5V\" at 30mm 22mm on base; magnet 10mm x 2mm at 14mm 11mm 46mm 11mm";
    let (with, d, l) = closed(&format!("above 2mm; {marks}"));
    let with = with.unwrap_or_else(|e| panic!("{e:?}"));
    // One stroke of 10 mm by 0.8 mm with round ends, and the serifs, if the letter has some; 0.4 mm deep.
    let taken = (bare.lid.volume() - with.lid.volume()) / 0.4;
    assert!(taken > 8.0 + 0.50 && taken < 2.5 * 8.5, "{taken}");
    let top = with.lid.bounds().unwrap().1[2];
    assert!(nihilo_geom::exact::intersect(with.lid.section(top - 0.1), &[circle((20.0, 15.0), 0.3)]).is_empty());
    assert!(!nihilo_geom::exact::intersect(with.lid.section(top - 0.5), &[circle((20.0, 15.0), 0.3)]).is_empty());
    // Before a magnet of 10 x 2 mm stands a skin of 0.8 mm, it has room for itself, and a wall around it.
    let low = with.base.bounds().unwrap().0[2];
    let there = |up: f64, r: f64| -> f64 {
        nihilo_geom::exact::intersect(with.base.section(low + up), &[circle((46.0, 11.0), r)]).iter().map(|a| a.size()).sum()
    };
    let disc = |r: f64| r * r * std::f64::consts::PI;
    assert!((there(0.79, 5.0) - disc(5.0)).abs() < 1e-6 && there(0.81, 5.0) == 0.0 && there(2.79, 5.0) == 0.0);
    assert!((there(2.79, 5.9) - (disc(5.9) - disc(5.1))).abs() < 1e-6 && there(3.0, 5.9) == 0.0);
    assert!(try_out("marks", &[("marks".into(), d, l)], &[""]).is_empty());

    for (case, message, help) in [
        ("text \"plus\" at 30mm 30mm", "runs into an opening", "`rot`"),
        ("text \"plus\" at 62mm 20mm", "edge of the lid", "`size`"),
        ("text \"plus\" at 30mm 15mm size 3mm", "runs together", "size 4.8mm"),
        ("wall 1mm; text \"plus\" at 30mm 15mm", "too thin", "wall 1.2mm"),
        ("magnet 10mm x 2mm at 5mm 5mm", "a screw", "another place"),
        ("magnet 10mm x 5mm at 30mm 15mm", "3.9 mm into the case, and the board is in the way", "below 4.1mm"),
        ("magnet 10mm x 3mm at 30mm 30mm on lid", "runs into an opening", "another place"),
    ] {
        let found = closed(&format!("above 2mm; {case}")).0.expect_err(case);
        let [d] = &found.0[..] else { panic!("{case}: {found:?}") };
        assert!(d.code == "M001" && d.message.contains(message), "{case}: {}", d.message);
        assert!(d.help.as_ref().unwrap().contains(help), "{case}: {d:?}");
    }
    // Of two sizes, a line each.
    assert!(closed("above 2mm; magnet 10mm x 2mm at 14mm 11mm; magnet 6mm x 2mm at 46mm 11mm").0.is_ok());
    // What the help says is enough, and no more than that.
    assert!(closed("above 2mm; below 4.1mm; magnet 10mm x 5mm at 30mm 15mm").0.is_ok());
    assert!(closed("above 2mm; below 4mm; magnet 10mm x 5mm at 30mm 15mm").0.is_err());
}

/// A door for the cells opens and closes without opening the case. The referee does so.
#[test]
fn doors_open_and_hold() {
    let device = |case: &str, screw: &str| {
        let board = format!("size 80mm x 50mm; corner 2mm; screws \"{screw}\" inset 3.5mm; place l at 40mm 6mm");
        let d = common::device("l: Led(red)", &board, case);
        let l = scatter(&d, 1).unwrap();
        (enclosure(&d, &l).map(Option::unwrap), d, l)
    };
    let mut some = Vec::new();
    for (name, case, screw) in [
        ("one", "above 2mm; below 9mm; door 40mm x 22mm at 40mm 25mm", "M2.5"),
        ("upright M2", "wall 1.2mm; below 10mm; above 2mm; door 14mm x 24mm at 30mm 25mm", "M2"),
        ("lid too, M3", "wall 3mm; below 9mm; above 11mm; door 40mm x 22mm at 40mm 25mm; door 30mm x 16mm at 40mm 25mm on lid", "M3"),
        ("a square", "above 2mm; below 12mm; door 24mm x 24mm at 24mm 25mm", "M2.5"),
    ] {
        let (e, d, l) = device(case, screw);
        let e = e.unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let doors = d.enclosure.as_ref().unwrap().doors.len();
        assert!(e.doors.len() == doors && e.door_screws.unwrap().count == 2 * doors as u32);
        some.push((name.to_string(), d, l));
    }
    assert!(try_out("doors", &some, &[""]).is_empty());

    for (case, message, help) in [
        ("above 2mm; door 40mm x 22mm at 40mm 25mm", "into the board", "`below "),
        ("above 2mm; below 9mm; door 40mm x 6mm at 40mm 25mm", "are wider", "wide and high"),
        ("above 2mm; below 9mm; door 40mm x 40mm at 40mm 31mm", "runs into an opening", "another place"),
        ("above 2mm; below 9mm; door 60mm x 22mm at 45mm 25mm", "edge of the base", "smaller"),
        (
            "above 2mm; below 9mm; door 30mm x 22mm at 40mm 25mm; text \"plus\" at 40mm 25mm on base",
            "runs into an opening",
            "another place",
        ),
        ("above 2mm; below 9mm; door 20mm x 16mm at 59mm 25mm; door 20mm x 16mm at 24mm 25mm", "runs into", "another place"),
    ] {
        let found = device(case, "M2.5").0.expect_err(case);
        let [d] = &found.0[..] else { panic!("{case}: {found:?}") };
        assert!(d.code == "M001" && d.message.contains(message), "{case}: {}", d.message);
        assert!(d.help.as_ref().unwrap().contains(help), "{case}: {d:?}");
    }
    // The help is enough.
    let help = device("above 2mm; door 40mm x 22mm at 40mm 25mm", "M2.5").0.unwrap_err().0[0].help.clone().unwrap();
    let below = help.split('`').nth(1).unwrap();
    assert!(device(&format!("above 2mm; {below}; door 40mm x 22mm at 40mm 25mm"), "M2.5").0.is_ok(), "{below}");
}

#[test]
fn the_same_input_gives_the_same_bytes() {
    let d = sentinel();
    let l = scatter(&d, 1).unwrap();
    let bytes = || {
        let e = enclosure(&d, &l).unwrap().unwrap();
        e.printed().map(|s| (s.step(), s.stl())).collect::<Vec<_>>()
    };
    assert!(bytes() == bytes());
}

/// An opening may be wider than it is high. Round ones are as wide as the smaller of
/// both, and what goes through them is thinner still.
#[test]
fn an_oblong_button_still_moves_and_a_light_keeps_its_size() {
    for size in [(8.0, 5.0), (5.0, 8.0)] {
        let board = "size 50mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place b at 14mm 15mm; place l at 34mm 15mm";
        let mut d = common::device("b: Button; l: Led(red)", board, "above 5mm");
        d.defs.iter_mut().flat_map(|d| &mut d.body.openings).for_each(|o| o.size_mm = size);
        let l = Layout { placements: d.real_parts().map(|p| nihilo_geom::place::fixed(&d, p.0).unwrap()).collect(), ..Layout::default() };
        let e = enclosure(&d, &l).unwrap().unwrap();
        let (low, high) = e.plungers[0].bounds().unwrap();
        let outside = high[2] - 1.0;
        for i in 0..((high[2] - low[2]) / 0.1) as i32 {
            let z = low[2] + 0.05 + 0.1 * f64::from(i);
            let part: Vec<_> = e.plungers[0].section(z).iter().map(Polygon::from).collect();
            let lid: Vec<_> = e.lid.section(z).iter().map(Polygon::from).collect();
            let shared = nihilo_geom::area(&nihilo_geom::intersect(&part, &lid));
            assert!(shared < 1e-3, "{size:?}: plunger and lid share {shared:.2} mm2 at {z:.2}");
        }
        let lid: Vec<_> = e.lid.section(outside - 0.5).iter().map(Polygon::from).collect();
        let disc = |r: f64| [Polygon::from(&circle((34.0, 15.0), r))];
        assert!(nihilo_geom::area(&nihilo_geom::intersect(&disc(2.45), &lid)) < 1e-3, "{size:?}: the light is covered");
        let ring = nihilo_geom::subtract(&disc(3.5), &disc(2.55));
        let solid = nihilo_geom::area(&nihilo_geom::intersect(&ring, &lid)) / nihilo_geom::area(&ring);
        assert!(solid > 0.99, "{size:?}: the hole of the light is wider than its part says: {solid:.2}");
    }
}

/// Two sockets may stand closer than their plugs are wide.
#[test]
fn two_plugs_do_not_get_in_each_others_way() {
    for k in 0..12 {
        let pitch = 10.7 + 0.25 * f64::from(k);
        let (a, b) = (22.0 - pitch / 2.0, 22.0 + pitch / 2.0);
        let board = format!(
            "size 45mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place a edge bottom at {a:.3}mm; place b edge bottom at {b:.3}mm"
        );
        let d = common::device("a: UsbC; b: UsbC", &board, "");
        let l = Layout { placements: d.real_parts().map(|p| nihilo_geom::place::fixed(&d, p.0).unwrap()).collect(), ..Layout::default() };
        let r = enclosure(&d, &l);
        // The package gives a plug and its grip 13 mm.
        assert_eq!(r.is_ok(), pitch >= 13.0, "sockets {pitch:.2} mm apart: {:?}", r.err());
    }
}

/// Lights in a row share a slot, which keeps a wall to the wide opening beside it.
#[test]
fn a_slot_for_lights_leaves_a_wall_to_a_button() {
    for x in [22.3, 22.4, 22.5, 24.0] {
        let board = format!(
            "size 44mm x 32mm; corner 3mm; screws \"M2.5\" inset 3.5mm; place b at 14.75mm 7.25mm; \
             place l0 at {x}mm 8mm; place l1 at {x}mm 6.5mm; place l2 at {x}mm 5mm"
        );
        let mut d = common::device("b: Button; l0: Led(red); l1: Led(red); l2: Led(red)", &board, "");
        let def = d.parts[d.part_by_path("b").unwrap()].def;
        d.defs[def].body.openings[0].size_mm = (12.0, 12.0);
        let l = Layout { placements: d.real_parts().map(|p| nihilo_geom::place::fixed(&d, p.0).unwrap()).collect(), ..Layout::default() };
        let refused = enclosure(&d, &l).err().map(|e| e.render(&Default::default()));
        assert_eq!(refused, None, "{x}");
    }
}

/// Nothing says that packages look like those of the registry.
#[test]
#[ignore = "takes minutes"]
fn odd_packages() {
    let some = common::odd(150);
    let refused = try_out("odd", &some, &["odd"]);
    common::print_refused(&some, &refused);
    assert!(refused.len() < some.len() * 9 / 10);
}

/// A plunger that would press into its own button does so wherever that is moved.
#[test]
fn a_button_inside_its_body_is_a_mistake_of_the_package() {
    let board = "size 40mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place b at 20mm 15mm";
    let mut d = common::device("b: Button", board, "above 4mm");
    let id = d.part_by_path("b").unwrap();
    let def = d.parts[id].def;
    d.defs[def].body.openings[0].at_mm.2 = 0.5;
    let l = Layout { placements: vec![nihilo_geom::place::fixed(&d, id).unwrap()], ..Layout::default() };
    let refused = enclosure(&d, &l).unwrap_err();
    let help = refused.0[0].help.as_deref().unwrap();
    assert!(help.contains("`opening button`") && !help.contains("move"), "{refused:?}");
}

/// A case that lies on four feet, one that stands in a foot on any side, also with openings and words where the slot is. The referee pushes it
/// in, shakes it, tilts it and prints it.
#[test]
fn it_stands_on_something() {
    let led = "size 60mm x 40mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place l at 30mm 30mm";
    let small = "size 24mm x 20mm; corner 2mm; screws \"M2\" inset 2.5mm; place l at 12mm 14mm";
    let low = "size 60mm x 40mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place l at 30mm 3mm; place e at 20mm 34mm";
    let device = |parts: &str, board: &str, case: &str| {
        let d = common::device(parts, board, &format!("above 2mm; {case}"));
        let l = scatter(&d, 1).unwrap();
        (enclosure(&d, &l).map(Option::unwrap), d, l)
    };
    let mut some = Vec::new();
    for (name, parts, board, case) in [
        ("lies", "l: Led(red)", led, "feet 8mm x 2mm"),
        ("lies small", "l: Led(red)", small, "feet 4mm x 1.5mm"),
        ("bottom", "l: Led(red)", led, "stands on bottom"),
        ("top with words", "l: Led(red)", led, "stands on top; text \"MAX\" at 20mm 36mm; text \"5 V\" at 40mm 35mm on base"),
        ("left", "l: Led(red)", led, "stands on left; corner 0mm"),
        ("right", "l: Led(red); u: UsbC", &format!("{led}; place u edge bottom at 30mm"), "stands on right"),
        ("lamp in the slot", "l: Led(red); e: Sht40", low, "stands on bottom"),
    ] {
        let (e, d, l) = device(parts, board, case);
        let e = e.unwrap_or_else(|e| panic!("{name}: {e:?}"));
        // The size that is told is that of all of it.
        let ends: Vec<_> = e.printed().map(|s| s.bounds().unwrap()).collect();
        let across =
            [0, 1, 2].map(|k| ends.iter().map(|e| e.1[k]).fold(f64::MIN, f64::max) - ends.iter().map(|e| e.0[k]).fold(f64::MAX, f64::min));
        let out = d.enclosure.as_ref().unwrap().feet.map_or(0.0, |f| f.thick_mm - 0.4);
        let size = d.size_mm();
        assert!(
            (size.0 - across[0]).abs() + (size.1 - across[1]).abs() + (size.2 - across[2] - out).abs() < 1e-6,
            "{name}: {size:?} {across:?}"
        );
        some.push((name.to_string(), d, l));
    }
    assert!(try_out("stands", &some, &[""]).is_empty());

    for (parts, more, case, message, help) in [
        (
            "l: Led(red); u: UsbC",
            "; place u edge bottom at 30mm",
            "stands on bottom",
            "u looks out of the bottom side",
            "`stands on top` or `stands on left`",
        ),
        ("l: Led(red)", "", "stands on left; feet 8mm x 2mm", "does not lie on `feet`", "leave out one"),
        ("l: Led(red)", "", "stands on left; ears 3.4mm", "is screwed to something", "leave out one"),
        ("l: Led(red)", "", "feet 12mm x 3mm", "no seat that a printer makes", "9.5 mm"),
        ("l: Led(red)", "", "feet 8mm x 0.5mm", "hardly come out", "thicker"),
        ("l: Led(red)", "", "wall 1mm; feet 8mm x 2mm", "too thin", "wall 1.2mm"),
    ] {
        let found = device(parts, &format!("{led}{more}"), case).0.expect_err(case);
        let d = found.0.iter().find(|d| d.message.contains(message)).unwrap_or_else(|| panic!("{case}: {found:?}"));
        assert!(d.code == "M001" && d.help.as_ref().unwrap().contains(help), "{case}: {d:?}");
    }
    let found = device("l: Led(red)", small, "feet 9.4mm x 2mm").0.expect_err("four of them side by side with the screws");
    assert!(found.0[0].message.contains("no room for four feet") && found.0[0].help.as_ref().unwrap().contains("smaller"), "{found:?}");
}

/// Words that find their own place stand beside their own part and not beside another one, and can be read.
#[test]
fn words_beside_a_button() {
    let board =
        "size 60mm x 40mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place a at 20mm 20mm; place b at 32mm 20mm; place l at 50mm 20mm";
    let device = |board: &str, case: &str| {
        let d = common::device("a: Button; b: Button; l: Led(red)", board, case);
        let l = scatter(&d, 1).unwrap();
        (enclosure(&d, &l).map(Option::unwrap), d, l)
    };
    let (bare, ..) = device(board, "above 2mm");
    let words = "text \"ON\" beside a; text \"OFF\" beside b rot 90deg; text \"OK\" beside l size 6mm";
    let (with, d, l) = device(board, &format!("above 2mm; {words}"));
    let (bare, with) = (bare.unwrap(), with.unwrap_or_else(|e| panic!("{e:?}")));
    let top = with.lid.bounds().unwrap().1[2] - 0.3;
    let cut = nihilo_geom::exact::subtract(bare.lid.section(top), with.lid.section(top));
    let mut count = [0; 3];
    for c in &cut {
        let r = c.bounds();
        let at = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
        let away = [20.0, 32.0, 50.0].map(|x: f64| (at.0 - x).hypot(at.1 - 20.0));
        let own = (0..3).min_by(|i, j| away[*i].total_cmp(&away[*j])).unwrap();
        assert!(away[own] < 16.0, "{at:?}");
        count[own] += 1;
    }
    assert_eq!(count, [2, 3, 2], "the letters of each");
    assert!(try_out("beside", &[("beside".into(), d, l)], &[""]).is_empty());

    let (found, ..) = device(board, "above 2mm; text \"MUCH TOO LONG FOR THIS\" beside a");
    let found = found.expect_err("no room");
    assert!(found.0[0].message.contains("beside a there is no room") && found.0[0].help.as_ref().unwrap().contains("`size`"), "{found:?}");
}
