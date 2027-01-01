//! What makes a board work and no rule of a factory asks for: which parts have to stand
//! together, and which apart.

use nihilo_fab::{LayoutOptions, drc, layout};
use nihilo_geom::{Point, place};
use nihilo_ir::*;

#[allow(dead_code)]
#[path = "layout/devices.rs"]
mod devices;

fn laid_out(d: &Design, seed: u64) -> Layout {
    let l = layout(d, &LayoutOptions { effort: 2, seed }).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let found = drc(d, &l);
    assert!(l.unrouted.is_empty() && !found.has_errors(), "{}", found.render(&Default::default()));
    l
}

/// Millimetres that a current runs outside of the parts on its way through all of them and
/// around, from the pad on one net to that of the next part. `stops` are parts, each with the
/// net that leads to the next one.
fn around(d: &Design, l: &[Placement], stops: &[(&str, &str)]) -> f64 {
    let pads = |path: &str, net: &str| -> Vec<Point> {
        let (part, net) = (d.part_by_path(path).unwrap(), d.net_by_name(net).unwrap());
        let p = l.iter().find(|p| p.part == part).unwrap();
        p.pads(d.footprint(part)).filter(|(x, ..)| d.pad_net(part, x) == Some(net)).map(|x| x.1).collect()
    };
    let next = stops.iter().cycle().skip(1);
    let way = |((a, net), (b, _)): (&(&str, &str), &(&str, &str))| {
        let (from, to) = (pads(a, net), pads(b, net));
        from.iter().flat_map(|a| to.iter().map(move |b| (a.0 - b.0).hypot(a.1 - b.1))).fold(f64::INFINITY, f64::min)
    };
    stops.iter().zip(next).map(way).sum()
}

/// The current of a half bridge jumps between its transistors in nanoseconds, so capacitor,
/// transistors and shunt stand around a small loop. Where only the length of all tracks counted
/// it was 19 to 50 mm long.
#[test]
fn the_loop_of_a_half_bridge_is_small() {
    let d = devices::power_stage(3, "size 56mm x 44mm");
    let node = |path: &str| {
        let q = d.part_by_path(path).unwrap();
        let pin = d.def(q).pins.iter().position(|p| p.name == "S").unwrap();
        d.nets[d.parts[q].pins[pin].unwrap()].name.clone()
    };
    let mut all = Vec::new();
    for seed in 1..=6 {
        let l = laid_out(&d, seed);
        // Any capacitor will do, but each leg needs its own.
        let mut caps: Vec<usize> = (0..3).collect();
        for i in 0..3 {
            let [high, low, shunt] = ["qh", "ql", "rs"].map(|p| format!("{p}{i}"));
            let (phase, foot) = (node(&high), node(&low));
            let through = |c: &usize| {
                let cap = format!("c{c}");
                around(&d, &l.placements, &[(&cap, "VM"), (&high, &phase), (&low, &foot), (&shunt, "GND")])
            };
            let (at, mm) = caps.iter().map(through).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            caps.remove(at);
            all.push((mm * 10.0).round() / 10.0);
        }
    }
    assert!(all.iter().all(|mm| *mm < 12.0), "{all:?}");
}

/// Millimetres between the courtyards of two parts.
fn apart(d: &Design, l: &Layout, a: &str, b: &str) -> f64 {
    let yard = |path: &str| {
        let part = d.part_by_path(path).unwrap();
        place::rect(l.placement(part).unwrap(), &d.footprint(part).courtyard)
    };
    yard(a).distance(&yard(b))
}

/// Where there is room, a filter stands away from transistors that it is not connected to, and
/// a thermometer from what gets warm.
#[test]
fn what_disturbs_others_stands_apart() {
    let d = devices::power_stage(3, "size 70mm x 56mm");
    let (mut noise, mut heat) = (Vec::new(), Vec::new());
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    for seed in 1..=3 {
        let l = laid_out(&d, seed);
        let transistors: Vec<String> = (0..3).flat_map(|i| [format!("qh{i}"), format!("ql{i}")]).collect();
        let nearest = |path: &str, others: &[String]| others.iter().map(|q| apart(&d, &l, path, q)).fold(f64::INFINITY, f64::min);
        noise.extend((0..3).map(|i| tenth(nearest(&format!("cf{i}"), &transistors))));
        heat.push(tenth(nearest("air", &[&transistors[..], &["reg".into()]].concat())));
    }
    assert!(noise.iter().all(|mm| *mm > 4.0) && heat.iter().all(|mm| *mm > 9.0), "noise {noise:?}, heat {heat:?}");
}

/// A crystal moves a few microamperes, and what its wires pick up or let pass to ground shifts
/// or stops the clock: it stands at its pins, its capacitors beside it, the transistors far away.
#[test]
fn a_crystal_stands_at_its_pins() {
    let d = devices::power_stage(3, "size 70mm x 56mm");
    let (mut longest, mut noise): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    for seed in 1..=6 {
        let l = laid_out(&d, seed);
        let clock = d.part_by_path("clock").unwrap();
        for net in ["A", "B"].map(|n| d.parts[clock].pins[d.def(clock).pins.iter().position(|p| p.name == n).unwrap()].unwrap()) {
            let track: f64 = l.tracks.iter().filter(|t| t.net == net).map(|t| (t.from.0 - t.to.0).hypot(t.from.1 - t.to.1)).sum();
            longest.push(tenth(track));
        }
        let near = ["qh0", "qh1", "qh2", "ql0", "ql1", "ql2"].map(|q| apart(&d, &l, "clock", q));
        noise.push(tenth(near.into_iter().fold(f64::INFINITY, f64::min)));
    }
    assert!(longest.iter().all(|mm| *mm < 10.0) && noise.iter().all(|mm| *mm > 4.0), "tracks {longest:?}, noise {noise:?}");
}

/// A spark into a contact is over within nanoseconds, and every millimetre up to the part that takes
/// it adds volts for everything behind.
#[test]
fn what_takes_a_spark_stands_at_its_plug() {
    let d = devices::sparks("size 80mm x 56mm; place usb edge left; place feed edge right");
    let mut all = Vec::new();
    for seed in 1..=6 {
        let l = laid_out(&d, seed);
        for (clamp, plug, net) in [("tvs", "feed", "VM"), ("clamp", "usb", "DP1"), ("clamp", "usb", "DN1")] {
            let plug_part = d.part_by_path(plug).unwrap();
            let net = d.nets.iter().position(|n| n.name == net).or_else(|| d.parts[plug_part].pins[d.def(plug_part).pin(net).unwrap()]);
            let pads = |path: &str| -> Vec<(f64, f64)> {
                let part = d.part_by_path(path).unwrap();
                let at = l.placement(part).unwrap();
                at.pads(d.footprint(part)).filter(|(x, ..)| d.pad_net(part, x) == net).map(|x| x.1).collect()
            };
            let (from, to) = (pads(clamp), pads(plug));
            let far = from.iter().flat_map(|a| to.iter().map(move |b| (a.0 - b.0).hypot(a.1 - b.1))).fold(f64::INFINITY, f64::min);
            all.push((far * 10.0).round() / 10.0);
        }
    }
    assert!(all.iter().all(|mm| *mm < 8.0), "{all:?}");
}

/// Where the source sends it away, the rule says how far the spark has to go: at least as far as
/// the straight line, and not at all for one that stands right.
#[test]
fn a_spark_on_a_long_way_is_told() {
    let d = devices::sparks("size 80mm x 56mm; place usb edge left at 40mm; place feed edge right; place clamp at 40mm 12mm");
    let l = laid_out(&d, 1);
    let told: Vec<Diag> = drc(&d, &l).0.into_iter().filter(|x| x.code == "F032").collect();
    let [one] = &told[..] else { panic!("{told:?}") };
    let straight = one.data["straight_mm"].as_f64().unwrap();
    let said =
        one.message.contains("a spark into usb.D") && one.message.contains(&format!("before clamp, {:.3} mm away, takes it", straight));
    assert!(said && straight > 30.0 && straight <= one.data["is_mm"].as_f64().unwrap(), "{}, {}", one.message, one.data);
    // From the clamp to the left edge it is 40 mm, less the depth of the socket.
    assert!(one.data["is_mm"].as_f64().unwrap() > 30.0, "{}", one.data);
}

/// Three switches of a supply had their diodes in a column 52 mm away, and nothing said so.
#[test]
fn a_diode_far_from_its_switch_is_told() {
    let told = |place: &str| {
        let d = devices::design_of(&format!(
            "use passive, connector/screw-terminal, power/tps2553, diode/schottky
            device Cut {{
                net VIN 5V
                net OUT 5V
                net GND ground
                a: Screw2
                a.P1 -- VIN
                a.P2 -- GND
                b: Screw2
                b.P1 -- OUT
                b.P2 -- GND
                sw: Tps2553dbvr
                sw.IN -- VIN
                sw.EN -- VIN
                sw.GND -- GND
                sw.OUT -- OUT
                sw.ILIM -- r: Res(27k) -- GND
                kick: Schottky(1A, 40V)
                kick.A -- GND
                kick.K -- OUT
                board {{ size 80mm x 30mm; test-points none; place sw at 15mm 15mm; {place} }}
            }}"
        ));
        let l = laid_out(&d, 1);
        drc(&d, &l).0.into_iter().filter(|x| x.code == "F033").collect::<Vec<_>>()
    };
    let far = told("place kick at 67mm 15mm");
    let [one] = &far[..] else { panic!("{far:?}") };
    assert!(one.message.contains("between sw.OUT and kick") && one.severity == Severity::Note, "{}", one.message);
    // At least the straight line between the two middles, less what the parts are long.
    assert!(one.data["is_mm"].as_f64().unwrap() > 45.0, "{}", one.data);
    assert_eq!(one.help.as_deref(), Some("write `place kick near sw.OUT within 5mm`"));
    let near = told("place kick near sw.OUT within 5mm");
    assert!(near.is_empty(), "{near:?}");
}

/// Capacitors of the size 1206 at a socket. `board` is a line of its block.
fn bulky(board: &str, half: &str) -> Design {
    devices::design_of(&format!(
        "use passive, connector/header
        part Bulk {{
            class capacitor
            brief \"Ceramic, 1206\"
            pin 1 A passive
            pin 2 B passive
            through A B
            model {{ capacitor c A B farads 10uF v_half {half} }}
            footprint \"1206\" {{
                pad 1 rect 1.1mm x 1.8mm at -1.5mm 0mm
                pad 2 rect 1.1mm x 1.8mm at 1.5mm 0mm
            }}
            body 3.2mm x 1.6mm x 1.6mm color \"#b59a74\"
        }}
        device Bulky {{
            net V 12V
            net GND ground
            feed: Header4
            feed.P1 -- V
            feed.P4 -- GND
            V -- a: Bulk -- GND
            V -- b: Bulk -- GND
            V -- c: Bulk -- GND
            V -- small: Cap(100nF) -- GND
            board {{ size 36mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; {board} }}
        }}"
    ))
}

/// A board bends where it is broken out of its panel and where it is screwed down. Large
/// ceramic capacitors crack there, so they stay away; who puts them there is told.
#[test]
fn large_ceramics_stay_away_from_the_edge() {
    let bends = |d: &Design, l: &Layout| drc(d, l).0.into_iter().find(|x| x.code == "F028");
    let d = bulky("place feed edge left", "8V");
    let mut mm = Vec::new();
    for seed in 1..=3 {
        let l = laid_out(&d, seed);
        assert_eq!(bends(&d, &l), None);
        let bodies = ["a", "b", "c"].map(|p| *l.placement(d.part_by_path(p).unwrap()).unwrap());
        mm.extend(bodies.iter().flat_map(|p| {
            let (x, y) = if p.rot_deg.rem_euclid(180.0) == 0.0 { (1.6, 0.8) } else { (0.8, 1.6) };
            [p.x_mm - x, 36.0 - p.x_mm - x, p.y_mm - y, 30.0 - p.y_mm - y]
        }));
    }
    assert!(mm.iter().all(|mm| *mm > 4.99), "{mm:?}");
    // 1.2 mm between body and edge.
    let there = "place feed edge left; place a at 18mm 2mm";
    let d = bulky(there, "8V");
    let found = bends(&d, &laid_out(&d, 1)).expect("a warning");
    assert!(!found.is_error());
    assert_eq!(found.message, "a is 1.2 mm from the edge of the board or a screw: ceramic of this size cracks when the board bends");
    // Without a loss under voltage it may be of another kind.
    let d = bulky(there, "0V");
    assert_eq!(bends(&d, &laid_out(&d, 1)), None);
}

/// 0.22 mm between the pads of two chips are more than the factory needs, and less than we
/// leave without being asked. What a package keeps free for a finger stays free.
#[test]
fn a_board_says_how_close_parts_may_stand() {
    let of = |rules: &str, courtyard: &str, y: f64| {
        devices::design_of(&format!(
            "part Chip {{
                class resistor
                brief \"Two pads\"
                pin 1 A passive
                pin 2 B passive
                through A B
                footprint \"0402\" {{
                    pad 1 rect 0.6mm x 0.6mm at -0.5mm 0mm
                    pad 2 rect 0.6mm x 0.6mm at 0.5mm 0mm
                    {courtyard}
                }}
                body 1mm x 0.5mm x 0.35mm color \"#202020\"
            }}
            device Close {{
                net V 5V
                net GND ground
                V -- a: Chip -- GND
                V -- b: Chip -- GND
                board {{ place a at 10mm 10mm; place b at 10mm {y}mm; size 20mm x 20mm; test-points none; rules {{ {rules} }} }}
            }}"
        ))
    };
    let code = |d: &Design| layout(d, &LayoutOptions { effort: 1, seed: 1 }).err().map(|e| e.0[0].code.clone());
    assert_eq!(code(&of("track 0.2mm", "", 10.82)).as_deref(), Some("F001"));
    assert_eq!(code(&of("part-gap 0.24mm", "", 10.82)).as_deref(), Some("F001"));
    laid_out(&of("part-gap 0.2mm", "", 10.82), 1);
    // More than usual is kept as well.
    assert_eq!(code(&of("track 0.2mm", "", 11.12)), None);
    assert_eq!(code(&of("part-gap 0.6mm", "", 11.12)).as_deref(), Some("F001"));
    let finger = "courtyard 2.1mm x 1.6mm";
    assert_eq!(code(&of("part-gap 0.2mm", finger, 11.5)).as_deref(), Some("F001"));
    assert_eq!(code(&of("part-gap 0.2mm", finger, 11.62)), None);
}

/// 48 V need 0.64 mm between bare pads, more than parts leave between each other. No track can
/// make up for what the places miss.
#[test]
fn pads_of_a_high_voltage_stand_apart() {
    let dividers: String = (0..8).map(|i| format!("VM -- a{i}: Res(100k) -- b{i}: Res(10k) -- GND\n")).collect();
    let d = devices::design_of(&format!(
        "use passive, connector/header
        device High {{
            net VM 48V
            net GND ground
            feed: Header4
            feed.P1 -- VM
            feed.P4 -- GND
            {dividers}
            board {{ size 14mm x 12mm; place feed edge left; test-points none; rules {{ clearance 0.3mm }} }}
        }}"
    ));
    for seed in 1..=6 {
        let l = nihilo_fab::layout_for(&d, &Default::default(), &LayoutOptions { effort: 2, seed }, &mut |w| {
            if !w.contains("attempts done") {
                println!("   {w}")
            }
        })
        .unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
        let near = drc(&d, &l).0.into_iter().filter(|f| f.code == "F010").map(|f| f.message).collect::<Vec<_>>();
        assert!(near.is_empty(), "{seed}: {near:?}");
    }
}

/// Two chips with a pin every half millimetre, one on each side, with `links` tracks from one to
/// the other and all other pins on headers around them.
fn back_to_back(side_mm: f64, links: usize) -> Design {
    const EACH: usize = 8;
    let pins = 4 * EACH;
    let (mut names, mut pads) = (String::new(), String::new());
    for i in 0..pins {
        let along = 0.5 * ((i % EACH) as f64 - (EACH - 1) as f64 / 2.0);
        let (x, y) = [(-2.45, -along), (along, -2.45), (2.45, along), (-along, 2.45)][i / EACH];
        let (w, h) = if (i / EACH).is_multiple_of(2) { (0.8, 0.3) } else { (0.3, 0.8) };
        names += &format!("pin {} P{i} passive\n", i + 1);
        pads += &format!("pad {} roundrect {w}mm x {h}mm at {x}mm {y}mm\n", i + 1);
    }
    let part = format!(
        "part Chip {{\nclass other\nbrief \"a chip\"\n{names}pin {0} EP ground\nfootprint \"QFN-32\" {{\n{pads}pad {0} rect 3.4mm x 3.4mm at 0mm 0mm\n}}\n\
         body 5mm x 5mm x 0.9mm leads 1mm color \"#202020\"\n}}",
        pins + 1
    );
    let mut s = String::from("net GND ground\na: Chip\nb: Chip { bottom }\na.EP -- GND\nb.EP -- GND\n");
    // Neighbours stay neighbours, as in a bus.
    for i in 0..links {
        s += &format!("a.P{i} -- b.P{}\n", links - 1 - i);
    }
    for (chip, k) in ["a", "b"].iter().flat_map(|c| (0..(pins - links) / 4).map(move |k| (c, k))) {
        s += &format!("h{chip}{k}: Header4\n");
        for j in 0..4 {
            s += &format!("{chip}.P{} -- h{chip}{k}.P{}\n", links + 4 * k + j, j + 1);
        }
    }
    let board = format!(
        "board {{ size {side_mm}mm x {side_mm}mm; layers 4; test-points none; rules {{ track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }} }}"
    );
    devices::design_of(&format!("use connector/header\n{part}\ndevice Two {{\n{s}{board}\n}}"))
}

/// Short wires draw two such chips to the same place, where no room is left for vias. More
/// room between parts alone took several rounds, and five times as long.
#[test]
fn chips_of_both_sides_leave_each_other_room_for_vias() {
    let d = back_to_back(30.0, 16);
    for seed in 1..=2 {
        let mut said = String::new();
        let mut say = |s: &str| said += s;
        let l = nihilo_fab::layout_for(&d, &Default::default(), &LayoutOptions { effort: 2, seed }, &mut say).unwrap();
        // Otherwise the board is no test of it.
        assert!(said.contains("trying more room between the pins of both sides"), "{seed}: {said}");
        assert!(!said.contains("trying more room between the parts"), "{seed}: {said}");
        let found = drc(&d, &l);
        assert!(l.unrouted.is_empty() && !found.has_errors(), "{seed}: {}", found.render(&Default::default()));
    }
}
