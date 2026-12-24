//! The rules for places, tried on parts of the registry.

use nihilo_geom::place::{Clash, Footing, at_edge, clashes, fixed, misses, needs};
use nihilo_ir::{Design, Layer, Layout, Placement, Side};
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
    Placement { part, x_mm, y_mm, rot_deg, layer: Layer::Top }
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
    assert_eq!(j.layer, Layer::Bottom);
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
    let below = |path: &str, y| Placement { layer: Layer::Bottom, ..put(&d, path, 25.0, y, 0.0) };
    assert_eq!(pair(oled, below("buzzer.bz", 20.0)), None);
    assert_eq!(pair(oled, below("buzzer.bz", 36.0)), Some(Clash::Floor));
    // Courtyards may touch.
    let half = |path: &str| d.footprint(d.part_by_path(path).unwrap()).courtyard.width() / 2.0;
    let side_by_side = 10.0 + half("c") + half("r");
    assert_eq!(pair(put(&d, "c", 10.0, 10.0, 0.0), put(&d, "r", side_by_side, 10.0, 0.0)), None);
    assert_eq!(pair(put(&d, "c", 10.0, 10.0, 0.0), put(&d, "r", side_by_side - 0.01, 10.0, 0.0)), Some(Clash::Floor));

    let alone = |p: Placement| Footing::new(&d, &p).clash_with_board(&d);
    assert_eq!(alone(put(&d, "c", 20.0, 20.0, 45.0)), None);
    assert_eq!(alone(put(&d, "c", 6.0, 3.5, 0.0)), Some(Clash::Screw));
    assert_eq!(alone(Placement { layer: Layer::Bottom, ..put(&d, "c", 6.0, 3.5, 0.0) }), Some(Clash::Screw));
    assert_eq!(alone(put(&d, "c", 1.0, 20.0, 0.0)), Some(Clash::Outline));
    // The socket may reach out, its solder joints may not.
    assert_eq!(alone(put(&d, "j", 25.0, 3.185, 0.0)), None);
    assert_eq!(alone(put(&d, "j", 25.0, 1.5, 0.0)), Some(Clash::Outline));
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
    layout.placements[i].layer = Layer::Bottom;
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
