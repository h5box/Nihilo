//! The whole of `layout()` on devices of all kinds, judged by the rules that the
//! rest of the crate judges it by.

use nihilo_fab::{LayoutOptions, layout, remarks};
use nihilo_geom::place;
use nihilo_ir::*;
use std::collections::BTreeSet;
use std::time::Instant;

#[allow(dead_code)]
#[path = "layout/devices.rs"]
mod devices;
#[path = "layout/legible.rs"]
mod legible;
#[allow(dead_code)]
#[path = "layout/measure.rs"]
mod measure;
#[path = "layout/picture.rs"]
mod picture;

use devices::{Recipe, Supply, design_of};

/// Lays a device out and demands all that has to be right.
fn laid_out(name: &str, d: &Design, effort: u32) -> Layout {
    let l = layout(d, &LayoutOptions { effort, ..LayoutOptions::default() }).unwrap_or_else(|e| panic!("{name}: {}", said(&e)));
    let faults = faults(d, &l);
    assert!(faults.is_empty(), "{name}: {faults:#?}");
    l
}

fn faults(d: &Design, l: &Layout) -> Vec<String> {
    let path = |p: PartId| &d.parts[p].path;
    let mut out: Vec<String> = Vec::new();
    let clashes = place::clashes(d, &l.placements);
    out.extend(clashes.iter().map(|(a, b, c)| format!("{} {:?} {c}", path(*a), b.map(path))));
    out.extend(place::misses(d, l).iter().map(|(p, h, by)| format!("{} misses {:?} by {by}", path(*p), d.parts[*p].hints[*h])));
    out.extend(l.unrouted.iter().map(|u| format!("not connected: {u:?}")));
    let parts: Vec<PartId> = d.real_parts().map(|(p, _)| p).collect();
    if l.placements.iter().map(|p| p.part).ne(parts) {
        out.push("not every part has its place".into());
    }
    out.extend(l.placements.iter().filter(|p| p.face != place::face(d, p.part)).map(|p| format!("{} is on the wrong side", path(p.part))));
    out.extend(legible::faults(d, l));
    // Vents, lights and buttons have to reach through the case.
    out.extend(nihilo_mech::enclosure(d, l).err().map(|e| said(&e)));
    out
}

fn said(e: &Diags) -> String {
    e.render(&Default::default())
}

fn device(name: &str) -> Design {
    devices::recipes().iter().find(|r| r.name == name).unwrap_or_else(|| panic!("no device {name}")).design()
}

#[test]
fn the_example() {
    let d = devices::sentinel();
    let l = laid_out("sentinel", &d, 2);
    let worst = measure::loops(&d, &l.placements).iter().map(|x| x.1).fold(0.0, f64::max);
    assert!(worst < 7.5, "a capacitor is {worst} mm away from its pins");
    let names = names_of_pins(&d);
    assert!(names.len() > 2 && legible::in_line(&d, &l, &names), "{:?}", l.texts);
}

fn names_of_pins(d: &Design) -> Vec<&str> {
    d.board.texts.iter().filter(|t| matches!(t.place, TextPlace::Near { pin: Some(_), .. })).map(|t| &t.text[..]).collect()
}

#[test]
fn the_guide_and_the_first_project() {
    laid_out("guide", &devices::guide(), 2);
    laid_out("blank", &devices::blank(), 1);
}

#[test]
fn both_sides_and_what_the_source_fixes() {
    for name in ["below", "fixed-mixture"] {
        let d = device(name);
        let l = laid_out(name, &d, 2);
        for p in &l.placements {
            if let Some(fixed) = place::fixed(&d, p.part) {
                assert_eq!(*p, fixed, "{name}");
            }
        }
    }
}

/// Without the lock file of the example its button and its light have other pins, and
/// the sensor would like to stand beside a screw.
#[test]
fn a_case_has_room_for_what_goes_through_it() {
    laid_out("sentinel", &devices::sentinel(), LayoutOptions::default().effort);
    for name in ["thermometer-case", "alarm-case", "clock-case"] {
        laid_out(name, &device(name), 1);
    }
}

/// Large holes for fingers: the case accepts the board as it comes, though a plunger needs
/// more room beside it than the hole.
#[test]
fn a_case_has_room_for_wide_buttons() {
    let r = Recipe { buttons: 2, lights: 3, sensors: 1, screws: true, enclosed: true, corner: 3.0, ..Recipe::default() };
    let below = "place sw0 bottom\n place sw1 bottom\n place mcu0 bottom\n place env0 bottom";
    for (size, links, board) in [((44.0, 32.0), 0, ""), ((42.0, 30.0), 1, below)] {
        let mut d = on_board(Recipe { links, ..r.clone() }, size, board);
        let button = d.part_by_path("sw0").unwrap();
        d.defs[d.parts[button].def].body.openings[0].size_mm = (12.0, 12.0);
        for seed in 1..=4 {
            let l = layout(&d, &LayoutOptions { effort: 1, seed }).unwrap_or_else(|e| panic!("{}", said(&e)));
            let refused = nihilo_mech::enclosure(&d, &l).err().map(|e| said(&e));
            assert_eq!(refused, None, "{size:?}, seed {seed}");
        }
    }
}

/// Two cables are plugged in at the same time, and the case is cut open for both. Nobody
/// says where the sockets go, or only at which edge.
#[test]
fn two_sockets_leave_each_other_room() {
    for (size, wishes) in [("34mm x 34mm", ""), ("36mm x 40mm", "place a edge left; place b edge left"), ("42mm x 24mm", "")] {
        let d = devices::two_sockets(&format!("size {size}; {wishes}"));
        for seed in 1..=6 {
            let l = layout(&d, &LayoutOptions { effort: 1, seed }).unwrap_or_else(|e| panic!("{size}: {}", said(&e)));
            assert_eq!(faults(&d, &l), Vec::<String>::new(), "{size}, seed {seed}");
        }
    }
}

/// The cell lies so low that only small parts have room below it.
#[test]
fn high_parts_stand_beside_a_cell() {
    let d = devices::two_sockets("size 50mm x 40mm; body \"cell\" 40mm x 18mm x 18mm at 25mm 20mm above 1.5mm");
    let l = layout(&d, &LayoutOptions { effort: 1, seed: 1 }).unwrap_or_else(|e| panic!("{}", said(&e)));
    assert_eq!(faults(&d, &l), Vec::<String>::new());
    // The sheet breaks its lines.
    let told = nihilo_fab::order_sheet(&d, &l, 1).split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        told.contains(
            "Fix the cell over the component side, 1.5 mm from the board, its middle 25 mm from the left and 20 mm from the lower edge."
        ),
        "{told}"
    );
    // Without the search it would be told of.
    let mut wrong = l.clone();
    let link = d.part_by_path("link").unwrap();
    let at = wrong.placements.iter_mut().find(|p| p.part == link).unwrap();
    (at.x_mm, at.y_mm) = (25.0, 20.0);
    assert!(faults(&d, &wrong).iter().any(|f| f.contains("lies over the board")), "{:?}", faults(&d, &wrong));
}

/// On a round board a socket ends at the chord as long as it is wide, with its pads on the board.
#[test]
fn sockets_look_out_of_a_round_board() {
    let d = devices::design_of(
        "use connector/usb-c, passive
        device Disc {
            net VBUS 5V
            net GND ground
            a: UsbC
            b: UsbC
            a.VBUS -- VBUS -- b.VBUS
            a.GND -- GND -- b.GND
            VBUS -- c: Cap(10uF) -- GND
            a.CC1 -- ra: Res(5.1k) -- GND
            b.CC1 -- rb: Res(5.1k) -- GND
            board { circle 50mm; place a edge left }
        }",
    );
    for seed in 1..=3 {
        let l = layout(&d, &LayoutOptions { effort: 1, seed }).unwrap_or_else(|e| panic!("{}", said(&e)));
        assert_eq!(faults(&d, &l), Vec::<String>::new(), "seed {seed}");
        // A circle of 25 mm rises 25 - sqrt(25^2 - 4.47^2) = 0.403 mm above a chord of 8.94 mm.
        let a = l.placement(d.part_by_path("a").unwrap()).unwrap();
        let inside = a.x_mm - 3.185;
        assert!((a.y_mm - 25.0).abs() > 0.5 || (0.4..0.61).contains(&inside), "{inside}");
    }
}

#[test]
fn lights_of_a_chain_stand_in_a_row() {
    let d = device("strip-8");
    let l = laid_out("strip-8", &d, 2);
    let lights: Vec<Placement> = (0..8).map(|i| *l.placement(d.part_by_path(&format!("px{i}")).unwrap()).unwrap()).collect();
    let distinct = |f: fn(&Placement) -> f64| lights.iter().map(|p| (f(p) * 1e6).round() as i64).collect::<BTreeSet<i64>>().len();
    let (across, up) = (distinct(|p| p.x_mm), distinct(|p| p.y_mm));
    assert!(across * up == 8 && across.min(up) <= 2, "one row, or two that run back and forth: {lights:?}");
    let straight = |w: &[Placement]| (w[0].x_mm - w[1].x_mm).abs() < 1e-6 || (w[0].y_mm - w[1].y_mm).abs() < 1e-6;
    assert!(lights.windows(2).all(straight), "from one to the next: {lights:?}");
}

#[test]
fn cables_come_to_the_edge() {
    for name in ["bare", "thermometer", "two-chips"] {
        let d = device(name);
        let l = laid_out(name, &d, 2);
        for p in l.placements.iter().filter(|p| d.def(p.part).class == PartClass::Connector) {
            let b = place::rect(p, &d.footprint(p.part).courtyard).bounds();
            let away = [b.min.0, d.board.width_mm - b.max.0, b.min.1, d.board.height_mm - b.max.1];
            assert!(away.iter().any(|mm| *mm < 1.0), "{name}: {} {away:?}", d.parts[p.part].path);
        }
    }
}

/// Three corners are enough, but no board lies on two.
#[test]
fn a_jig_can_hold_a_board_without_screws() {
    for name in ["bare", "blinker-crowded", "panel-crowded"] {
        let d = device(name);
        let l = laid_out(name, &d, 1);
        let held = measure::held_corners(&d, &l.placements);
        assert!(held >= 3, "{name}: only at {held} corners");
    }
}

#[test]
fn nothing_covers_a_text_of_the_source() {
    // The controller would like to stand in the middle of so narrow a board.
    let r = Recipe { supply: Supply::Bench, sensors: 1, buttons: 2, ..Recipe::default() };
    let d = on_board(r, (15.5, 31.0), "text \"T6\" at 8.25mm 17.25mm");
    for seed in 0..6 {
        let l = layout(&d, &LayoutOptions { effort: 1, seed }).unwrap_or_else(|e| panic!("{}", said(&e)));
        assert_eq!(legible::faults(&d, &l), Vec::<String>::new(), "seed {seed}");
    }
}

/// Resistors that belong to its pins would like to stand where their names are.
#[test]
fn the_names_of_a_header_keep_their_room() {
    let board = "text \"GND\" near link0.P1\n text \"TX\" near link0.P2\n text \"RX\" near link0.P3\n text \"3V3\" near link0.P4\n \
        place rtx0 near link0.P2 within 4mm\n place rrx0 near link0.P3 within 4mm";
    let d = Recipe { sensors: 1, links: 1, dividers: 2, density: 0.35, aspect: 3.0, board, ..Recipe::default() }.design();
    for seed in 1..=4 {
        let l = layout(&d, &LayoutOptions { effort: 1, seed }).unwrap_or_else(|e| panic!("{}", said(&e)));
        assert_eq!(legible::faults(&d, &l), Vec::<String>::new(), "seed {seed}");
    }
}

/// Names belong beside their pins, also on the side where nobody looks first. A connector
/// is named where its cable comes from, though its pins show on both.
#[test]
fn names_go_to_the_side_of_their_part() {
    let board = "text \"GND\" near link0.P1\n text \"TX\" near link0.P2\n text \"RX\" near link0.P3\n text \"3V3\" near link0.P4\n \
        text \"LINK\" near link0\n text \"+\" near dl0.A\n text \"-\" near dl0.K\n place link0 bottom\n place dl0 bottom";
    let d = Recipe { sensors: 1, links: 1, lights: 1, density: 0.35, board, ..Recipe::default() }.design();
    for seed in 1..=4 {
        let l = layout(&d, &LayoutOptions { effort: 1, seed }).unwrap_or_else(|e| panic!("{}", said(&e)));
        assert_eq!(faults(&d, &l), Vec::<String>::new(), "seed {seed}");
        for (text, layer) in [("TX", Face::Bottom), ("LINK", Face::Bottom), ("+", Face::Bottom), ("-", Face::Bottom)] {
            assert!(l.texts.iter().any(|t| t.text == text && t.face == layer), "{text}, seed {seed}");
        }
    }
}

/// A device with this board, `more` being lines of its board block.
fn on_board(r: Recipe, size: (f64, f64), more: &'static str) -> Design {
    design_of(&Recipe { board: more, ..r }.source(size))
}

fn angle(d: &Design, l: &Layout, part: &str) -> f64 {
    l.placement(d.part_by_path(part).unwrap()).unwrap().rot_deg
}

/// People look at it from where they read the names of the pins, unless the source says
/// otherwise.
#[test]
fn a_display_stands_upright() {
    for name in ["clock", "clock-case", "sensor-pair"] {
        let d = device(name);
        for seed in 1..=4 {
            let l = layout(&d, &LayoutOptions { effort: 1, seed }).unwrap_or_else(|e| panic!("{}", said(&e)));
            assert_eq!(angle(&d, &l, "oled"), 0.0, "{name}, seed {seed}");
            assert!(remarks(&d, &l).0.is_empty(), "{name}, seed {seed}");
        }
    }
}

/// The module is 27.3 mm wide and 27.8 mm high, and nothing may reach out of a case.
#[test]
fn a_display_that_fits_on_its_side_only_is_turned_and_named() {
    let r = Recipe { display: true, screws: true, enclosed: true, ..Recipe::default() };
    // Upright it is too high by a tenth only, which must not look like a good bargain.
    laid_out("nearly", &on_board(r.clone(), (60.0, 27.7), ""), 2);
    let d = on_board(r.clone(), (60.0, 27.5), "");
    let l = laid_out("low", &d, 2);
    let turned = angle(&d, &l, "oled");
    assert!([90.0, 270.0].contains(&turned), "{turned}");
    let said = remarks(&d, &l).0;
    let [note] = &said[..] else { panic!("{said:?}") };
    assert!(note.code == "F022" && note.severity == Severity::Note && note.subject == ["oled"], "{note:?}");
    // What it proposes to keep the display as it is does that, and silences the note.
    let help = note.help.as_deref().unwrap();
    let place = help.split('`').find(|s| s.starts_with("place oled at") && !s.ends_with("rot 0deg")).unwrap();
    let kept = on_board(r, (60.0, 27.5), place.to_string().leak());
    let l = laid_out("kept", &kept, 2);
    assert_eq!(angle(&kept, &l, "oled"), turned);
    assert!(remarks(&kept, &l).0.is_empty());
}

/// The plug with its grip is wider than the socket. A display that reaches both long edges
/// leaves it little room there, and may not stand before it.
#[test]
fn a_plug_that_gets_past_the_display() {
    let r = Recipe { display: true, screws: true, enclosed: true, ..Recipe::default() };
    for (x, turn, seed) in [(32.25, 90, 1), (24.75, 90, 2), (24.75, 90, 3), (33.75, 270, 4)] {
        let place = format!("place oled at {x}mm 13.75mm rot {turn}deg");
        let d = on_board(r.clone(), (60.0, 27.5), place.leak());
        let l = layout(&d, &LayoutOptions { seed, effort: 2 }).unwrap_or_else(|e| panic!("{}", said(&e)));
        assert!(faults(&d, &l).is_empty(), "{x} mm, seed {seed}: {:#?}", faults(&d, &l));
    }
}

/// What the compiler says about something that cannot fit.
fn refused(d: &Design) -> Vec<Diag> {
    let started = Instant::now();
    let e = layout(d, &LayoutOptions { effort: 2, ..LayoutOptions::default() }).expect_err("this does not fit");
    println!("{:.1} s\n{}", started.elapsed().as_secs_f64(), said(&e));
    assert!(e.0.iter().all(|e| e.code == "F001" && e.help.is_some()), "{e:?}");
    e.0
}

fn names(all: &[Diag], subject: &[&str]) -> bool {
    all.iter().any(|e| subject.iter().all(|s| e.subject.iter().any(|x| x == s) && e.message.contains(s)))
}

#[test]
fn too_many_parts() {
    let all = Recipe { chips: 2, sensors: 2, lights: 6, buttons: 6, buzzer: true, ..Recipe::default() };
    // More courtyards than board.
    let e = refused(&on_board(all.clone(), (24.0, 20.0), ""));
    assert!(e[0].message.contains("has 462 mm²"), "{}", e[0].message);
    // Just enough board, if parts could be cut into pieces.
    let e = refused(&on_board(all, (30.0, 24.0), ""));
    assert!(e[0].message.contains("in the best arrangement found"), "{}", e[0].message);
}

#[test]
fn two_parts_fixed_in_one_place() {
    let r = Recipe { buttons: 2, ..Recipe::default() };
    let e = refused(&on_board(r, (40.0, 30.0), "place sw0 at 20mm 20mm\n place sw1 at 22mm 21mm"));
    assert!(names(&e, &["sw0", "sw1"]), "{e:?}");
}

#[test]
fn a_part_larger_than_the_board() {
    let r = Recipe { display: true, ..Recipe::default() };
    let e = refused(&on_board(r, (40.0, 20.0), ""));
    assert!(names(&e, &["oled"]), "{e:?}");
}

#[test]
fn an_edge_that_screws_take_up() {
    let r = Recipe { buttons: 1, screws: true, ..Recipe::default() };
    let e = refused(&on_board(r, (12.0, 60.0), "place sw0 edge bottom"));
    assert!(names(&e, &["sw0"]) && e[0].message.contains("`place sw0 edge bottom`"), "{e:?}");
}

/// Wishes that can only be kept by parts in each other's way do not make a board too small.
#[test]
fn wishes_that_leave_no_room() {
    let r = Recipe { corner: 3.0, ..Recipe::default() };
    let d = on_board(r, (40.0, 40.0), "place mcu0 edge bottom\n place mcu0.c_vdd edge left");
    let part = |path: &str| d.real_parts().find(|(_, x)| x.path == path).map(|(p, _)| p).unwrap();
    let steps = || (0..=160).map(|k| 0.25 * k as f64);
    let kept = steps().flat_map(|x| steps().map(move |y| (x, y))).any(|(x, y)| {
        let mut placements = vec![place::at_edge(&d, part("mcu0"), Side::Bottom, x), place::at_edge(&d, part("mcu0.c_vdd"), Side::Left, y)];
        placements.sort_by_key(|p| p.part);
        place::clashes(&d, &placements).is_empty() && place::misses(&d, &Layout { placements, ..Layout::default() }).is_empty()
    });
    assert!(!kept, "there is a place for these two");
    let e = refused(&d);
    let all = ["place mcu0 edge bottom", "place mcu0.c_vdd edge left", "place mcu0.c_vdd near mcu0.VDD within 3mm"];
    assert!(e.len() == 1 && all.iter().all(|w| e[0].message.contains(&format!("`{w}`"))), "{e:?}");
    assert_eq!(e[0].message.matches("`place ").count(), 3, "nothing else has to do with it: {e:?}");
}

#[test]
fn wishes_that_contradict_each_other() {
    let r = Recipe { buttons: 1, ..Recipe::default() };
    let e = refused(&on_board(r.clone(), (40.0, 30.0), "place rl0 near mcu0.VDD within 2mm\n place rl0 away mcu0 10mm"));
    let both = ["`place rl0 near mcu0.VDD within 2mm`", "`place rl0 away mcu0 10mm`"];
    assert!(e.len() == 1 && names(&e, &["rl0"]) && both.iter().all(|w| e[0].message.contains(w)), "{e:?}");
    assert_eq!(e[0].message.matches("`place ").count(), 2, "nothing else has to do with it: {e:?}");
    let e = refused(&on_board(r.clone(), (40.0, 30.0), "place sw0 at 5mm 5mm\n place mcu0 at 35mm 25mm\n place sw0 near mcu0 within 3mm"));
    assert!(names(&e, &["sw0"]), "{e:?}");
    // At the edge the pads of the socket are too far away, whichever side it takes.
    let e = refused(&on_board(r.clone(), (40.0, 30.0), "place usb.rcc2 edge right at 15mm"));
    let both = ["`place usb.rcc2 edge right at 15mm`", "`place usb.rcc2 near usb.j.CC2 within 6mm`"];
    assert!(names(&e, &["usb.rcc2"]) && both.iter().all(|w| e[0].message.contains(w)), "{e:?}");
    // Pulled from three sides, of which any two are too much: what fixes these two belongs to it.
    let pulled = "place sw0 at 10mm 10mm\n place rl0 near sw0 within 2mm\n place sw1 at 50mm 10mm
 place rl0 near sw1 within 2mm\n place sw2 at 30mm 30mm\n place rl0 near sw2 within 2mm";
    let e = refused(&on_board(Recipe { buttons: 3, ..r }, (60.0, 40.0), pulled));
    let named: Vec<bool> = pulled.split("\n ").map(|w| e[0].message.contains(&format!("`{w}`"))).collect();
    let pulls = named.chunks(2).filter(|x| **x == [true, true]).count();
    assert!(e.len() == 1 && pulls == 2, "{e:?}");
    assert_eq!(e[0].message.matches("`place ").count(), 4, "nothing else has to do with it: {e:?}");
}

/// A capacitor that the compiler wants close to its pin, and a hole in the lid that
/// wants nothing there.
#[test]
fn an_opening_keeps_parts_away() {
    let mut d = design_of(&Recipe { sensors: 1, ..Recipe::default() }.source((40.0, 30.0)));
    let sensor = d.part_by_path("env0").unwrap();
    d.defs[d.parts[sensor].def].body.openings[0].size_mm = (12.0, 12.0);
    let e = refused(&d);
    let said = &e[0];
    assert!(said.message.contains("the wish of the compiler (I001) `place env0.c_vdd near env0.VDD within 3mm`"), "{}", said.message);
    let help = said.help.as_deref().unwrap();
    assert!(help.contains("above env0") && help.contains("higher than 0.59 mm"), "{help}");
    assert!(["env0", "env0.c_vdd"].iter().all(|part| said.data["at_mm"][part][0].is_f64()), "{said:?}");
}

/// Processor time of this thread and all that it has waited for, seconds.
fn cpu() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let ticks: Vec<f64> = stat.rsplit(')').next().unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
    // Fields 14 and 15, counted behind the name; a hundredth of a second each.
    if ticks.len() > 12 { (ticks[10] + ticks[11]) / 100.0 } else { 0.0 }
}

/// Every device there is, with default options. Run it with
/// `cargo test --release -p nihilo-fab --test layout campaign -- --ignored --nocapture`;
/// `PICTURES=dir` writes drawings, `ONLY=name,name` chooses devices, `SEED` a seed.
#[test]
#[ignore = "takes minutes"]
fn campaign() {
    let only = std::env::var("ONLY").ok();
    let wanted = |n: &str| only.as_deref().is_none_or(|o| o.split(',').any(|x| x == n));
    let number = |name: &str, usual: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(usual);
    let o = LayoutOptions { seed: number("SEED", 1), effort: number("EFFORT", 8) as u32 };
    let own = [("sentinel", devices::sentinel()), ("guide", devices::guide()), ("blank", devices::blank())];
    let mut all: Vec<(&str, Design)> = own.into_iter().filter(|x| wanted(x.0)).collect();
    all.extend(devices::recipes().iter().filter(|r| wanted(r.name)).map(|r| (r.name, r.design())));
    println!("device               parts cover  clash miss open  vias  track   wire  loop  over named held    cpu   wall");
    let mut wrong = 0;
    for (name, d) in &all {
        let (started, before) = (Instant::now(), cpu());
        let l = match layout(d, &o) {
            Ok(l) => l,
            Err(e) => {
                println!("{name:20} {}", said(&e));
                wrong += 1;
                continue;
            }
        };
        let (wall, cpu) = (started.elapsed().as_secs_f64(), cpu() - before);
        let area = d.board.width_mm * d.board.height_mm;
        let track: f64 = l.tracks.iter().map(|t| (t.from.0 - t.to.0).hypot(t.from.1 - t.to.1)).sum();
        // The longest way through a decoupling capacitor, and by how much one is
        // longer than it had to be.
        let loops = measure::loops(d, &l.placements);
        let longest = loops.iter().map(|x| x.1).fold(0.0, f64::max);
        let over = loops.iter().map(|(x, l)| l - measure::least_loop(d, x)).fold(0.0, f64::max);
        println!(
            "{name:20} {:5} {:4.0}% {:6} {:4} {:4} {:5} {track:6.0} {:6.0} {longest:5.1} {over:5.1} {:4.0}% {:4} {cpu:6.1} {wall:6.1}",
            l.placements.len(),
            100.0 * devices::covered(d) / area,
            place::clashes(d, &l.placements).len(),
            place::misses(d, &l).len(),
            l.unrouted.len(),
            l.vias.iter().filter(|v| v.net != d.ground).count(),
            measure::wire_length(d, &l.placements),
            100.0 * legible::named_share(d, &l),
            measure::held_corners(d, &l.placements),
        );
        for f in faults(d, &l) {
            println!("    {f}");
            wrong += 1;
        }
        let names = names_of_pins(d);
        if !names.is_empty() && !legible::in_line(d, &l, &names) {
            println!("    the names of the pins are not in line");
        }
        if let Ok(dir) = std::env::var("PICTURES") {
            for (side, below) in [("top", false), ("below", true)] {
                let picture = picture::svg(d, &l, &picture::View { below, wires: Vec::new() });
                std::fs::write(format!("{dir}/{name}-{}-{side}.svg", o.seed), picture).unwrap();
            }
        }
    }
    assert_eq!(wrong, 0);
}
