//! Pairs of signals laid side by side, judged by the rule check, by an audit of the copper that
//! shares nothing with the router and, where it is installed, by KiCad.

#[path = "route/audit.rs"]
#[allow(dead_code)]
mod audit;
#[path = "pairs/joint.rs"]
mod joint;
#[path = "route/paper.rs"]
#[allow(dead_code)]
mod paper;
#[path = "layout/picture.rs"]
#[allow(dead_code)]
mod picture;
#[path = "kicad/referee.rs"]
mod referee;

use nihilo_fab::{LayoutOptions, drc, layout};
use nihilo_geom::classes::pair_form;
use nihilo_ir::*;
use nihilo_lang::{Project, compile};

/// A protector that the pair passes, and a chip with eight pins on each side of which two
/// neighbours are the pair. `SWAPPED` has them the other way round.
fn parts() -> String {
    let source = "source { mpn \"any\"; by-hand; price 0.1USD; as-of \"2026-12-24\" }";
    let chip = |name: &str, p: usize, n: usize| {
        let side = |first: usize, x: f64| {
            (0..8).map(move |k| {
                let y = if x < 0.0 { 1.75 - 0.5 * k as f64 } else { -1.75 + 0.5 * k as f64 };
                format!("pad {} rect 0.8mm x 0.25mm at {x}mm {y}mm\n", first + k)
            })
        };
        let pads: String = side(1, -2.4).chain(side(9, 2.4)).collect();
        let pins: String = (1..=16)
            .map(|k| match k {
                k if k == p => format!("pin {k} DP passive\n"),
                k if k == n => format!("pin {k} DN passive\n"),
                1 => "pin 1 VDD passive\n".into(),
                2 => "pin 2 GND passive\n".into(),
                k => format!("pin {k} IO{k} passive\n"),
            })
            .collect();
        format!(
            "part {name} {{\nclass other\nbrief \"Chip\"\n{pins}{source}\nfootprint \"{name}\" {{ {pads} courtyard 6mm x 4.6mm }}\nbody 4mm x 4mm x 1mm leads 0.5mm\n}}\n"
        )
    };
    let guard: String = [(1, -1.15, 0.95), (2, -1.15, 0.0), (3, -1.15, -0.95), (4, 1.15, -0.95), (5, 1.15, 0.0), (6, 1.15, 0.95)]
        .map(|(n, x, y)| format!("pad {n} rect 1.1mm x 0.6mm at {x}mm {y}mm\n"))
        .concat();
    let guard = format!(
        "part Guard {{\nclass other\nbrief \"Protector\"\npin 1 6 A passive\npin 3 4 B passive\npin 2 GND passive\npin 5 VBUS passive\n{source}\nfootprint \"SOT-23-6\" {{ {guard} courtyard 3.6mm x 3.4mm }}\nbody 1.6mm x 2.9mm x 1.1mm leads 0.5mm\n}}\n"
    );
    // Lies across the board, so that who wants to pass has to go below it.
    let wall = format!(
        "part Wall {{\nclass connector\nbrief \"Wall\"\npin 1 A passive\n{source}\nfootprint \"WALL\" {{ pad 1 rect 38.4mm x 1mm at 0mm 0mm\ncourtyard 38.4mm x 1.2mm }}\nbody 38mm x 1mm x 1mm leads 0.5mm\n}}\n"
    );
    [guard, chip("Phy", 5, 4), chip("Swapped", 4, 5), wall].concat()
}

/// A plug, a protector and a chip on a board with these lines more.
fn device(chip: &str, wires: &str, board: &str) -> Design {
    let source = format!(
        "use connector/usb-c\nuse passive\n{}\ndevice Link {{
            net V5 5V\nnet GND ground\nnet DP\nnet DN\n
            j: UsbC\nj.VBUS -- V5\nj.GND -- GND\nj.SHELL -- GND
            j.CC1 -- r1: Res(5.1k) -- GND\nj.CC2 -- r2: Res(5.1k) -- GND
            j.DP1 -- DP\nj.DP2 -- DP\nj.DN1 -- DN\nj.DN2 -- DN
            g: Guard\ng.GND -- GND\ng.VBUS -- V5\ng.A -- DP\ng.B -- DN
            u: {chip}\nu.VDD -- V5\nu.GND -- GND\nu.DP -- DP\nu.DN -- DN
            V5 -- c: Cap(1uF, volts: 25V) -- GND
            {wires}
            board {{ size 40mm x 40mm; test-points none\n{board} }}
        }}",
        parts()
    );
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source);
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

/// The other parts out of the way.
const ASIDE: &str = "place r1 at 6mm 12mm; place r2 at 34mm 12mm; place c at 34mm 16mm";

fn laid(name: &str, d: &Design) -> Layout {
    let l = layout(d, &LayoutOptions { seed: 1, effort: 1 }).unwrap_or_else(|e| panic!("{e:?}"));
    if let Some(dir) = std::env::var_os("ROUTE_OUT") {
        let at = std::path::Path::new(&dir).join(name);
        std::fs::write(at.with_extension("svg"), picture::svg(d, &l, &picture::View { below: false, wires: Vec::new() })).unwrap();
    }
    l
}

/// The plug below, the protector above it and then the chip, so that all pads face each other.
const LINE: &str = "place j edge bottom at 20mm; place g at 20mm 14mm rot 90deg; place u at 20mm 28mm rot 90deg";

/// Nothing is wrong with it, by the rule check and by the audit.
#[track_caller]
fn right(name: &str, d: &Design) -> Layout {
    let l = laid(name, d);
    let found = drc(d, &l);
    assert!(found.0.is_empty(), "{name}: {}", found.render(&Default::default()));
    assert_eq!(audit::audit(d, &l), [""; 0], "{name}");

    l
}

/// As [`right`], and nor has KiCad anything against it.
#[track_caller]
fn right_for_kicad(name: &str, d: &Design) -> Layout {
    let l = right(name, d);
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pairs-{name}"));
    _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.json")), paper::numbers(d, &l).to_string()).unwrap();
    for (name, found) in paper::kicad(&dir).into_iter().flatten() {
        assert_eq!(found, [], "{name}");
    }
    l
}

/// Layers in which the two run side by side for 2 mm at least, and how many
/// vias have one of the other net beside them. The four contacts of the plug cross each other
/// once on their own.
fn used(d: &Design, l: &Layout) -> (Vec<u8>, usize) {
    let p = &d.pairs[0];
    let wide = |t: &Track| (t.width_mm - pair_form(&d.board, t.layer, p.ohms).width_mm).abs() < 1e-9;
    let long = |t: &Track| (t.from.0 - t.to.0).hypot(t.from.1 - t.to.1);
    let own = |layer: u8| l.tracks.iter().filter(move |t| t.layer.0 == layer && p.nets.contains(&t.net) && wide(t));
    let layers = (0..d.board.layers).filter(|k| own(*k).map(long).sum::<f64>() > 4.0).collect();
    let of = |n: NetId| l.vias.iter().filter(move |v| v.net == n);
    let beside = |v: &&Via| of(p.nets[1]).any(|o| (v.x_mm - o.x_mm).hypot(v.y_mm - o.y_mm) < 1.0);
    (layers, of(p.nets[0]).filter(beside).count())
}

/// What is wrong with eight layouts of the pair with many parts around it, and these wishes.
fn eight(wishes: &str) -> Vec<String> {
    let more: String = (0..6).map(|i| format!("V5 -- x{i}: Res(10k) -- u.IO{} -- y{i}: Cap(100nF) -- GND\n", i + 9)).collect();
    let d = device("Swapped", &format!("{more}pair DP DN 90ohm"), &format!("layers 4; {wishes}"));
    std::thread::scope(|s| {
        let one = |seed: u64| {
            let l = layout(&d, &LayoutOptions { seed, effort: 1 }).unwrap_or_else(|e| panic!("{e:?}"));
            if let Some(dir) = std::env::var_os("ROUTE_OUT") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("free{seed}.svg")),
                    picture::svg(&d, &l, &picture::View { below: false, wires: Vec::new() }),
                )
                .unwrap();
            }
            drc(&d, &l).0.into_iter().map(|f| format!("{seed}: {} {}", f.code, f.message)).collect::<Vec<_>>()
        };
        let all: Vec<_> = (0..8).map(|seed| s.spawn(move || one(seed))).collect();
        all.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

/// Parts that nobody gave a place stay out of the way of a pair, whichever places are tried.
#[test]
fn others_leave_the_straight_way_free() {
    assert_eq!(eight(LINE), [""; 0]);
}

/// Nor has anybody to say which way round the protector and the chip belong, or where they stand.
#[test]
fn both_ends_face_each_other() {
    assert_eq!(eight("place j edge bottom at 20mm; place g at 20mm 14mm; place u at 20mm 28mm"), [""; 0]);
    assert_eq!(eight("place j edge bottom at 20mm"), [""; 0]);
}

#[test]
fn usb_on_four_layers() {
    let d = device("Swapped", "pair DP DN 90ohm", &format!("layers 4; {LINE}; {ASIDE}"));
    let l = right_for_kicad("usb", &d);
    assert_eq!(used(&d, &l), (vec![0], 0));
    assert_eq!(l, layout(&d, &LayoutOptions { seed: 1, effort: 1 }).unwrap(), "the same again");
}

#[test]
fn lengths_are_made_equal() {
    let places = "layers 4; place j edge bottom at 12mm; place g at 20mm 16mm rot 0deg; place u at 30mm 28mm rot 90deg";
    let d = device("Swapped", "pair DP DN 90ohm within 0.127mm", &format!("{places}; {ASIDE}"));
    right_for_kicad("strict", &d);
}

/// A protector that stands across the way: the pair comes in on its one side and goes on from the
/// other, and what joins the two below it is as long for the one as for the other.
#[test]
fn through_a_protector_that_stands_across() {
    let place = |g: &str| {
        let places = format!("place j edge bottom at 20mm; place g at {g}; place u at 24mm 28mm rot 90deg; {ASIDE}");
        device("Phy", "pair DP DN 90ohm within 0.5mm", &format!("layers 4\n{places}"))
    };
    for (name, g) in [("left", "18mm 13mm"), ("middle", "20mm 14mm"), ("right", "23.3mm 15mm"), ("far", "26mm 14.7mm")] {
        right(&format!("across-{name}"), &place(g));
    }
    // So close to the plug there is no room for a detour, and the check says what is missing.
    let d = place("20.7mm 12mm");
    let found = drc(&d, &laid("across-below", &d));
    assert_eq!(found.0.iter().map(|f| f.code.as_str()).collect::<Vec<_>>(), ["F025"], "{}", found.render(&Default::default()));
}

/// Pins 0.5 mm apart, out of which the pair has to run straight for a little while, and a plug with such contacts around the
/// corner: as USB comes in on the board between the joints of an arm.
#[test]
fn out_of_narrow_pins_and_around_the_corner() {
    let source = "use connector/usb-c\nuse passive\nuse protection/tpd2s701\ndevice Corner {
        net V5 5V\nnet V33 3.3V\nnet GND ground\nnet DP\nnet DN\n
        j: UsbC\nj.VBUS -- V5\nj.GND -- GND\nj.SHELL -- GND
        j.CC1 -- r1: Res(5.1k) -- GND\nj.CC2 -- r2: Res(5.1k) -- GND
        g: Tpd2s701\ng.VPWR -- V5\ng.VREF -- V33\ng.GND -- GND\ng.EN -- GND\ng.MODE -- GND
        V5 -- c1: Cap(1uF, volts: 25V) -- GND\nV33 -- c2: Cap(1uF) -- GND
        pair DP DN 90ohm\ng.VDP -- j.DP1 -- j.DP2 -- DP\ng.VDM -- j.DN1 -- j.DN2 -- DN
        board { size 40mm x 40mm; layers 4; test-points none\nplace j edge top at 20mm; place g at 18.75mm 30.5mm rot 180deg; place c1 at 22.75mm 29.75mm rot 180deg; place r1 at 22.75mm 31.25mm rot 0deg }
    }";
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&project);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let l = laid("corner", &d);
    let of_pair: Vec<String> =
        drc(&d, &l).0.iter().filter(|f| ["F023", "F025", "F026"].contains(&&f.code[..])).map(|f| f.message.clone()).collect();
    assert_eq!(of_pair, [""; 0]);
    assert_eq!(used(&d, &l).1, 0, "both stay on their side");
}

/// Something lies across the whole board: the pair goes below it and comes back, on a board with
/// six layers above a plane of its own on either side.
#[test]
fn through_the_board_and_back() {
    let wires = "pair DP DN 90ohm\nw: Wall\nw.A -- V5";
    for (name, layers, below) in [("two", "", 1), ("six", "layers 6; finish enig; rules { track 0.13mm; clearance 0.13mm }; ", 5)] {
        let d = device("Swapped", wires, &format!("{layers}{LINE}; {ASIDE}; place w at 20mm 21mm"));
        let l = right_for_kicad(name, &d);
        assert_eq!(used(&d, &l), (vec![0, below], 2), "{name}");
    }
}

/// Without a layer that has ground next to it on the other side, and with parts that stand
/// askew, nothing is laid as a pair. The router makes the connections, and the check says that
/// they are none.
#[test]
fn what_cannot_be_a_pair() {
    let wires = "pair DP DN 90ohm\nw: Wall\nw.A -- V5";
    let wall = device("Swapped", wires, &format!("layers 4; {LINE}; {ASIDE}; place w at 20mm 21mm"));
    let askew = LINE.replace("28mm rot 90deg", "28mm rot 107deg");
    let askew = device("Swapped", "pair DP DN 90ohm", &format!("layers 4; {askew}; {ASIDE}"));
    for (name, d) in [("wall", wall), ("askew", askew)] {
        let l = laid(name, &d);
        assert_eq!(audit::audit(&d, &l), [""; 0], "{name}");
        assert_eq!(l.unrouted, [], "{name}");
        assert!(drc(&d, &l).0.iter().any(|f| f.code == "F023" && f.is_error()), "{name}");
    }
}

/// A cable of 15 contacts, 0.5 mm apart, and a chip with the same row, as a camera has them: three
/// pairs with ground between all of them. `turned` has the row of the chip the other way round.
fn camera(turned: bool, places: &str) -> Design {
    let source = "source { mpn \"any\"; by-hand; price 0.1USD; as-of \"2026-12-24\" }";
    let row = |name: &str, back: bool| {
        let pads: String = (1..=15)
            .map(|k| {
                let x = 0.5 * (k as f64 - 8.0) * if back { -1.0 } else { 1.0 };
                format!("pad {k} rect 0.3mm x 1.2mm at {x}mm 1.5mm\n")
            })
            .collect();
        let pins: String = (1..=15)
            .map(|k| match (k <= 10, k % 3) {
                (true, 1) => format!("pin {k} G{k} passive\n"),
                (true, 2) => format!("pin {k} N{} passive\n", k / 3),
                (true, _) => format!("pin {k} P{} passive\n", k / 3 - 1),
                _ => format!("pin {k} S{k} passive\n"),
            })
            .collect();
        format!(
            "part {name} {{\nclass other\nbrief \"Row\"\n{pins}{source}\nfootprint \"{name}\" {{ {pads} courtyard 9mm x 6mm }}\nbody 8mm x 3mm x 1mm leads 0.5mm\n}}\n"
        )
    };
    let mut wires = String::new();
    for i in 0..3 {
        wires += &format!("net P{i}\nnet N{i}\na.P{i} -- P{i}\nb.P{i} -- P{i}\na.N{i} -- N{i}\nb.N{i} -- N{i}\npair P{i} N{i} 100ohm\n");
    }
    (0..4).for_each(|i| wires += &format!("a.G{0} -- GND\nb.G{0} -- GND\n", 3 * i + 1));
    (11..15).for_each(|k| wires += &format!("a.S{k} -- r{k}: Res(22) -- b.S{k}\n"));
    wires += "V33 -- a.S15\nV33 -- b.S15\nV33 -- c1: Cap(100nF) -- GND\nV33 -- c2: Cap(1uF) -- GND\n";
    let source = format!(
        "use passive\n{}{}\ndevice Eye {{\nnet V33 3.3V\nnet GND ground\na: Cable\nb: Chip\n{wires}\nboard {{ size 40mm x 40mm; test-points none; layers 4\n{places} }}\n}}",
        row("Cable", false),
        row("Chip", turned)
    );
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source);
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

#[test]
fn three_pairs_of_a_camera() {
    right_for_kicad("camera", &camera(true, "place a at 20mm 8mm; place b at 20mm 30mm rot 180deg"));
    right("camera-aside", &camera(true, "place a at 14mm 8mm; place b at 26mm 30mm rot 180deg"));
    right("camera-free", &camera(true, "place a at 20mm 8mm"));
}

/// USB of a small controller: 12 Mbit/s do not mind, as long as the way is short.
#[test]
fn slow_edges_only_get_a_word() {
    let askew = LINE.replace("28mm rot 90deg", "28mm rot 107deg");
    let mut d = device("Swapped", "pair DP DN 90ohm", &format!("layers 4; {askew}; {ASIDE}"));
    let l = laid("slow", &d);
    let u = d.parts.iter().position(|p| p.path == "u").unwrap();
    let pin = |name: &str| d.def(u).pins.iter().position(|p| p.name == name).unwrap();
    d.functions.push(PinFunction {
        part: u,
        label: "pc".into(),
        interface: Interface::Usbfs,
        pins: vec![("dp".into(), pin("DP")), ("dm".into(), pin("DN"))],
        peripheral: "USB".into(),
        channel: None,
        remap: Default::default(),
        attrs: Default::default(),
        origin: None,
    });
    let codes = |l: &Layout| drc(&d, l).0.iter().filter(|f| f.code == "F023").map(Diag::is_error).collect::<Vec<_>>();
    assert_eq!(codes(&l), [false]);
    // The same with 100 mm of wire more, there and back along the longest of its tracks.
    let mut long = l.clone();
    let length = |t: &Track| (t.from.0 - t.to.0).hypot(t.from.1 - t.to.1);
    let own = long.tracks.iter().filter(|t| d.pairs[0].nets.contains(&t.net));
    let t = *own.max_by(|a, b| length(a).total_cmp(&length(b))).unwrap();
    long.tracks.extend(vec![t; (100.0 / length(&t)).ceil() as usize]);
    assert_eq!(codes(&long), [true]);
}
