//! The rules for places, tried on parts of the registry.

use nihilo_geom::place::{Clash, Footing, at_edge, clashes, fixed, misses, needs, takes_yard};
use nihilo_geom::{copper, plug, surface};
use nihilo_ir::{Cutout, Design, EnclosureSpec, Face, Layout, PIN1_DOT_MM, PartId, Placement, Side, Via};
use nihilo_lang::{Project, compile};

const PARTS: &str = "
    net V3 3.3V
    net GND ground
    j: UsbC
    j.GND -- GND
    link: Header4
    link.P1 -- GND
    link.P2 -- V3
    oled: Oled096
    oled.VCC -- V3
    oled.GND -- GND
    mcu: Ch32v003
    mcu.VDD -- V3
    mcu.VSS -- GND
    mcu.i2c(bus) -- oled.i2c
    V3 -- c: Cap(100nF) { near mcu.VDD } -- GND
    V3 -- r: Res(1k) -- led: Led(green) -- GND
    mcu.in(button) -- sw: Button -- GND
    buzzer: Buzzer
    buzzer.vcc -- V3
    buzzer.gnd -- GND
    mcu.pwm(tone) -- buzzer.drive
";

fn device(board: &str) -> Design {
    let uses = "connector/usb-c, connector/header, display/oled-096, mcu/ch32v003, led/indicator, switch/ts1187a, sounder/mlt8530";
    let source =
        format!("use {uses}\ndevice T {{ {PARTS}\nboard {{ size 50mm x 38mm; corner 3mm; screws \"M2.5\" inset 3.5mm; {board} }} }}");
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source);
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

fn put(d: &Design, path: &str, x_mm: f64, y_mm: f64, rot_deg: f64) -> Placement {
    let part = d.part_by_path(path).unwrap_or_else(|| panic!("no {path}"));
    Placement { part, x_mm, y_mm, rot_deg, face: Face::Top }
}

fn at(p: Placement) -> (f64, f64, f64) {
    let round = |x: f64| (x * 1e6).round() / 1e6;
    (round(p.x_mm), round(p.y_mm), p.rot_deg)
}

#[test]
fn parts_at_an_edge() {
    let d = device("");
    let part = |path: &str| d.part_by_path(path).unwrap();
    // A socket turns its mouth outwards.
    let j = part("j");
    assert_eq!(at(at_edge(&d, j, Side::Bottom, 25.0)), (25.0, 3.185, 0.0));
    assert_eq!(at(at_edge(&d, j, Side::Right, 19.0)), (46.815, 19.0, 90.0));
    assert_eq!(at(at_edge(&d, j, Side::Top, 25.0)), (25.0, 34.815, 180.0));
    assert_eq!(at(at_edge(&d, j, Side::Left, 19.0)), (3.185, 19.0, 270.0));
    // Everything else lies along the edge, a quarter of a millimetre inside.
    let link = part("link");
    assert_eq!(at(at_edge(&d, link, Side::Right, 19.0)), (47.95, 19.0, 0.0));
    assert_eq!(at(at_edge(&d, link, Side::Left, 19.0)), (2.05, 19.0, 0.0));
    assert_eq!(at(at_edge(&d, link, Side::Bottom, 19.0)), (19.0, 2.05, 90.0));
    assert_eq!(at(at_edge(&d, link, Side::Top, 19.0)), (19.0, 35.95, 90.0));
    for side in [Side::Left, Side::Right, Side::Bottom, Side::Top] {
        for id in [j, link] {
            assert_eq!(clashes(&d, &[at_edge(&d, id, side, 19.0)]), [], "{side:?}");
        }
    }
}

#[test]
fn a_part_below_faces_out_as_well() {
    let d = device("place j edge left at 19mm; place j bottom");
    let j = fixed(&d, d.part_by_path("j").unwrap()).unwrap();
    assert_eq!(j.face, Face::Bottom);
    // Its mouth looks towards negative y of the footprint.
    let mouth = j.apply((0.0, -3.675));
    assert!(mouth.0 < 0.0 && (mouth.1 - 19.0).abs() < 1e-9, "{mouth:?}");
}

#[test]
fn what_stands_in_the_way() {
    let d = device("");
    let pair = |a: Placement, b: Placement| {
        let (x, y) = (Footing::new(&d, &a), Footing::new(&d, &b));
        assert_eq!(x.clash(&y), y.clash(&x));
        x.clash(&y)
    };
    let oled = put(&d, "oled", 25.0, 23.6, 0.0);
    // The display stands on its header; flat parts fit under the glass.
    assert_eq!(pair(oled, put(&d, "c", 25.0, 20.0, 0.0)), None);
    assert_eq!(pair(oled, put(&d, "c", 25.0, 36.0, 0.0)), Some(Clash::Floor));
    assert_eq!(pair(oled, put(&d, "buzzer.bz", 25.0, 20.0, 0.0)), Some(Clash::Body));
    assert_eq!(pair(oled, put(&d, "led", 25.0, 20.0, 0.0)), Some(Clash::Covered));
    // Its plated holes also need the other side, where the glass does not matter.
    let below = |path: &str, y| Placement { face: Face::Bottom, ..put(&d, path, 25.0, y, 0.0) };
    assert_eq!(pair(oled, below("buzzer.bz", 20.0)), None);
    assert_eq!(pair(oled, below("buzzer.bz", 36.0)), Some(Clash::Through));
    // Courtyards may touch.
    let half = |path: &str| d.footprint(d.part_by_path(path).unwrap()).courtyard.width() / 2.0;
    let side_by_side = 10.0 + half("c") + half("r");
    assert_eq!(pair(put(&d, "c", 10.0, 10.0, 0.0), put(&d, "r", side_by_side, 10.0, 0.0)), None);
    assert_eq!(pair(put(&d, "c", 10.0, 10.0, 0.0), put(&d, "r", side_by_side - 0.01, 10.0, 0.0)), Some(Clash::Floor));

    let alone = |p: Placement| Footing::new(&d, &p).clash_with_board(&d);
    assert_eq!(alone(put(&d, "c", 20.0, 20.0, 45.0)), None);
    assert_eq!(alone(put(&d, "c", 6.0, 3.5, 0.0)), Some(Clash::Screw));
    assert_eq!(alone(Placement { face: Face::Bottom, ..put(&d, "c", 6.0, 3.5, 0.0) }), Some(Clash::Screw));
    assert_eq!(alone(put(&d, "c", 1.0, 20.0, 0.0)), Some(Clash::Outline));
    // The socket may reach out, its solder joints may not.
    assert_eq!(alone(put(&d, "j", 25.0, 3.185, 0.0)), None);
    assert_eq!(alone(put(&d, "j", 25.0, 1.5, 0.0)), Some(Clash::Outline));
}

/// What has no part yet is judged like a flat part with the same courtyard, all over the board.
#[test]
fn a_yard_without_a_part() {
    let mut d = device("");
    d.board.cutouts.push(Cutout { x_mm: 30.0, y_mm: 20.0, w_mm: 8.0, h_mm: 3.0, corner_mm: 0.5, rot_deg: 30.0 });
    let (mut free, mut shut) = (0, 0);
    for i in 0..130 {
        for k in 0..100 {
            let (x, y) = (-1.0 + 0.401 * f64::from(i), -1.0 + 0.403 * f64::from(k));
            let foot = Footing::new(&d, &put(&d, "c", x, y, 0.0));
            let yard = &foot.floor(Face::Top)[0];
            let fits = foot.clash_with_board(&d).is_none();
            assert_eq!(takes_yard(&d, yard), fits, "at {x} {y}");
            if fits { free += 1 } else { shut += 1 }
        }
    }
    assert!(free > 5000 && shut > 1000, "{free} {shut}");
}

/// The buzzer may be 0.3 mm wider than its drawing says.
#[test]
fn bodies_of_one_height_keep_apart() {
    let d = device("");
    let half = |path: &str| {
        let part = d.part_by_path(path).unwrap();
        d.body(part).size_mm.0 / 2.0
    };
    let oled = Footing::new(&d, &put(&d, "oled", 25.0, 23.6, 0.0));
    let middle = d.body(d.part_by_path("buzzer.bz").unwrap()).offset_mm.0;
    for (gap, clash) in [(-0.1, Some(Clash::Body)), (0.1, Some(Clash::Body)), (0.29, Some(Clash::Body)), (0.3, None), (0.5, None)] {
        let x = 25.0 + half("oled") + gap + half("buzzer.bz") - middle;
        let bz = Footing::new(&d, &put(&d, "buzzer.bz", x, 20.0, 0.0));
        assert_eq!(oled.clash(&bz), clash, "{gap} mm apart");
    }
    // What is so low that it fits under the glass may stand right beside it.
    let c = Footing::new(&d, &put(&d, "c", 25.0 + half("oled") + half("c"), 20.0, 0.0));
    assert_eq!(oled.clash(&c), None);
}

/// Over the edge that it faces it reaches on purpose, over the others not.
#[test]
fn a_socket_keeps_to_the_board_on_its_other_sides() {
    let mut d = device("");
    let j = d.part_by_path("j").unwrap();
    let c = d.footprint(j).courtyard;
    d.board.holes.clear();
    for case in [false, true] {
        d.enclosure = case.then(EnclosureSpec::default);
        for (side, length) in [(Side::Bottom, 50.0), (Side::Right, 38.0), (Side::Top, 50.0), (Side::Left, 38.0)] {
            for (near, sign) in [(0.0, 1.0), (length, -1.0)] {
                let at = |gap: f64| Footing::new(&d, &at_edge(&d, j, side, near + sign * (gap + c.width() / 2.0))).clash_with_board(&d);
                assert_eq!(at(0.2), Some(Clash::Outline), "{side:?} {near}");
                assert_eq!(at(3.0), None, "{side:?} {near}");
            }
        }
    }
}

/// The package gives a plug and its grip 13 mm, more than the socket needs.
#[test]
fn plugs_need_room_beside_each_other() {
    let mut d = device("");
    let j = d.part_by_path("j").unwrap();
    d.parts.push(d.parts[j].clone());
    let other = d.parts.len() - 1;
    for case in [false, true] {
        d.enclosure = case.then(EnclosureSpec::default);
        let pair = |a: Placement, b: Placement| Footing::new(&d, &a).clash(&Footing::new(&d, &b));
        for side in [Side::Bottom, Side::Left] {
            let at = |apart: f64| pair(at_edge(&d, j, side, 10.0), at_edge(&d, other, side, 10.0 + apart));
            assert_eq!(at(13.0), None);
            assert_eq!(at(12.9), case.then_some(Clash::Plugs));
        }
        assert_eq!(pair(at_edge(&d, j, Side::Bottom, 10.0), at_edge(&d, other, Side::Top, 10.0)), None);
    }
}

/// The dot beside pin 1 stays as far from the openings of the solder mask as the
/// factory needs, also where these are larger than their pads.
#[test]
fn the_dot_moves_away_from_larger_openings() {
    let mut d = device("");
    let parts: Vec<PartId> = d.real_parts().map(|p| p.0).filter(|p| d.footprint(*p).pin1_mark.is_some()).collect();
    assert!(parts.len() > 4);
    for margin in [0.0, 0.03, 0.05, 0.1, 0.2] {
        d.board.rules.mask_margin_mm = margin;
        for &part in &parts {
            let (dot, was) = (surface::pin1_dot(&d, part).unwrap(), d.footprint(part).pin1_mark.unwrap());
            let l =
                Layout { placements: vec![Placement { part, x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, face: Face::Top }], ..Layout::default() };
            let own = surface::openings(&d, &l, Face::Top).into_iter().filter(|o| matches!(o.origin, copper::Origin::Pad(..)));
            let gap = own.map(|o| o.shape.distance_to(dot)).fold(f64::INFINITY, f64::min) - PIN1_DOT_MM / 2.0;
            assert!(gap > surface::INK_GAP_MM - 1e-5, "{} with {margin}: {gap}", d.parts[part].path);
            assert!((dot.0 - was.0).hypot(dot.1 - was.1) <= margin * 1.5 + 1e-5, "{}", d.parts[part].path);
        }
    }
}

/// A dot over a tented hole is printed on a dent, or not at all: it makes way, stays clear of what is open, and still
/// stands at pin 1.
#[test]
fn the_dot_makes_way_for_a_via() {
    let d = device("");
    let parts: Vec<PartId> = d.real_parts().map(|p| p.0).filter(|p| d.footprint(*p).pin1_mark.is_some()).collect();
    let mut moved = 0;
    for &part in &parts {
        for (face, rot_deg) in [(Face::Top, 0.0), (Face::Top, 90.0), (Face::Bottom, 180.0)] {
            let at = Placement { part, x_mm: 25.0, y_mm: 19.0, rot_deg, face };
            let dot = |l: &Layout| {
                let dots = surface::ink(&d, l, face).into_iter().filter(|i| i.mark == surface::Mark::Pin1(part));
                dots.map(|i| i.from).next().unwrap()
            };
            let mut l = Layout { placements: vec![at], ..Layout::default() };
            let was = dot(&l);
            let via = |x_mm: f64, y_mm: f64| Via { net: 0, x_mm, y_mm, drill_mm: 0.3, diameter_mm: 0.5 };
            // Beside it nothing changes.
            l.vias = vec![via(was.0 + 0.46, was.1)];
            assert_eq!(dot(&l), was);
            l.vias = vec![via(was.0 + 0.1, was.1)];
            let is = dot(&l);
            if is == was {
                continue;
            }
            moved += 1;
            let hole = (is.0 - was.0 - 0.1).hypot(is.1 - was.1) - 0.15 - PIN1_DOT_MM / 2.0;
            assert!(hole > 0.1 - 1e-6, "{}: {hole}", d.parts[part].path);
            let open = surface::unprintable(&d, &l, face).into_iter().map(|o| o.shape.distance_to(is)).fold(f64::INFINITY, f64::min);
            assert!(open - PIN1_DOT_MM / 2.0 > surface::INK_GAP_MM - 1e-6, "{}: {open}", d.parts[part].path);
            let closest = |p: (f64, f64)| {
                let pads = d.footprint(part).pads.iter().enumerate();
                pads.map(|(i, pad)| (nihilo_geom::place::pad(&at, pad).distance_to(p), i)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1
            };
            assert_eq!(closest(is), closest(was), "{}", d.parts[part].path);
        }
    }
    assert!(moved > 2 * parts.len(), "{moved} of {}", 3 * parts.len());
}

#[test]
fn hints_are_measured() {
    let d = device(
        "place led at 10mm 20mm rot 90deg; place r near led within 1mm; place buzzer.bz away mcu 10mm; place link edge right; place sw bottom",
    );
    let part = |path: &str| d.part_by_path(path).unwrap();
    let mut layout =
        Layout { placements: d.real_parts().map(|(id, p)| put(&d, &p.path, 25.0 + id as f64, 18.0, 0.0)).collect(), ..Default::default() };
    let missed = |layout: &Layout, path: &str| {
        let id = d.part_by_path(path).unwrap();
        misses(&d, layout).into_iter().find(|m| m.0 == id).map_or(0.0, |m| m.2)
    };
    for path in ["led", "link", "sw", "buzzer.bz"] {
        assert!(missed(&layout, path) > 0.0, "{path}");
    }
    let mut set = |path: &str, x: f64, y: f64, rot: f64| {
        let i = layout.placements.iter().position(|p| p.part == part(path)).unwrap();
        layout.placements[i] = put(&d, path, x, y, rot);
    };
    set("led", 10.0, 20.0, 90.0);
    set("mcu", 25.0, 19.0, 0.0);
    set("buzzer.bz", 45.0, 35.0, 0.0);
    set("r", 10.0, 25.0, 0.0);
    // The capacitor's pad on V3 is 2 mm to the right of the supply pin.
    let mcu = d.def(part("mcu"));
    let vdd = &mcu.pins[mcu.pin("VDD").unwrap()].pads[0];
    let pad = d.footprint(part("mcu")).pads.iter().find(|p| p.num == *vdd).unwrap();
    let own = &d.footprint(part("c")).pads[0];
    set("c", 25.0 + pad.x + 2.0 - own.x, 19.0 + pad.y - own.y, 0.0);
    let i = layout.placements.iter().position(|p| p.part == part("link")).unwrap();
    layout.placements[i] = at_edge(&d, part("link"), Side::Right, 7.0);
    let i = layout.placements.iter().position(|p| p.part == part("sw")).unwrap();
    layout.placements[i].face = Face::Bottom;
    for path in ["led", "link", "sw", "buzzer.bz", "c"] {
        assert_eq!(missed(&layout, path), 0.0, "{path}");
    }
    // 5 mm between the origins, less what each reaches towards the other. The LED
    // is turned: its positive x looks up.
    let gap = 5.0 - d.footprint(part("led")).courtyard.x1 + d.footprint(part("r")).courtyard.y0;
    assert!((missed(&layout, "r") - (gap - 1.0)).abs() < 1e-9, "{} {gap}", missed(&layout, "r"));
}

/// Parts in rows have sides on one line, where rounding decides on which side of
/// each other they are.
#[test]
fn aligned_parts_that_overlap() {
    let d = device("");
    let half = |path: &str, turn: usize| {
        let c = d.footprint(d.part_by_path(path).unwrap()).courtyard;
        let (w, h) = (c.width() / 2.0, c.height() / 2.0);
        if turn.is_multiple_of(2) { (w, h) } else { (h, w) }
    };
    for (a, b) in [("c", "c"), ("c", "r"), ("buzzer.bz", "sw"), ("buzzer.bz", "buzzer.bz")] {
        for (i, j) in (0..16).map(|k| (k / 4, k % 4)) {
            let (p, q) = (half(a, i), half(b, j));
            for (dx, dy) in (0..81).map(|k| (f64::from(k % 9) * 0.25, f64::from(k / 9) * 0.25)) {
                let x = Footing::new(&d, &put(&d, a, 7.0, 11.0, 90.0 * i as f64));
                let y = Footing::new(&d, &put(&d, b, 7.0 + dx, 11.0 - dy, 90.0 * j as f64));
                let expected = (p.0 + q.0 - dx > 0.002 && p.1 + q.1 - dy > 0.002).then_some(Clash::Floor);
                assert_eq!(x.clash(&y), expected, "{a} {b} {i} {j} {dx} {dy}");
            }
        }
    }
}

#[test]
fn what_parts_take_up() {
    let d = device("");
    let part = |path: &str| d.part_by_path(path).unwrap();
    // Pins through the board need both sides, all of them inside the courtyard.
    let link = needs(&d, part("link"));
    assert_eq!((link.own.len(), link.other.len()), (1, 4));
    assert_eq!(link.own[0].area, d.footprint(part("link")).courtyard);
    // The body begins on the board; the lid is open where the pins come out.
    assert!(link.body.is_some_and(|(_, low, top)| (low, top) == (0.0, 8.6)) && link.open.len() == 1);
    // A pad with the room around it is as round as the pad, and wider.
    let first = &link.other[0];
    assert!((first.area.width() - 2.2).abs() < 1e-9 && first.corner_mm == 0.25, "{first:?}");
    assert!((link.other[1].corner_mm - 1.1).abs() < 1e-9);
    // Flat parts need nothing below, and a test point has no body.
    assert_eq!(needs(&d, part("c")).other, []);
    // The display hides what it stands above.
    let oled = needs(&d, part("oled"));
    assert!(oled.body.is_some_and(|(plan, low, _)| low == 1.5 && plan.width() > 20.0));
}

/// The plug with its grip is wider than the socket, and passes everything beside that.
#[test]
fn nothing_stands_where_a_plug_passes() {
    let mut d = device("");
    let j = d.part_by_path("j").unwrap();
    let way = plug::ways(&d, &at_edge(&d, j, Side::Bottom, 10.0)).next().unwrap();
    let socket = d.body(j).size_mm.0 / 2.0;
    assert!(way.along.1 - 10.0 > socket + 1.0, "{way:?}");
    let other = d.part_by_path("mcu").unwrap();
    let body = d.body(other).clone();
    for case in [false, true] {
        d.enclosure = case.then(EnclosureSpec::default);
        // Beside the socket, on its side with the pins away from it, and so far from the edge.
        let at = |from_edge: f64| {
            let (x, y) = (way.along.1 + body.size_mm.1 / 2.0 - 0.1, from_edge + body.size_mm.0 / 2.0);
            let p = Placement { part: other, x_mm: x, y_mm: y, rot_deg: 90.0, face: Face::Top };
            Footing::new(&d, &at_edge(&d, j, Side::Bottom, 10.0)).clash(&Footing::new(&d, &p))
        };
        assert_eq!(at(0.1), case.then_some(Clash::Barred));
        assert_eq!(at(0.21), None);
    }
}
