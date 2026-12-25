//! Boards on which some nets carry much more than a track can.

#[path = "route/audit.rs"]
#[allow(dead_code)]
mod audit;
#[path = "route/boards.rs"]
#[allow(dead_code)]
mod boards;
#[path = "route/paper.rs"]
#[allow(dead_code)]
mod paper;

use nihilo_fab::{LayoutOptions, Shown, drc, layout, layout_for, remarks, route_cool};

use nihilo_ir::*;
use std::path::Path;

/// A bridge after a common package of 5 x 6 mm with its shunts, wires, capacitors, and a chip
/// that drives and measures it.
fn bridge(layers: u8, phases: usize, amps: f64, senses: bool) -> Design {
    let mut s = String::from("net V3 3.3V\nnet GND ground\n");
    s += &format!(
        "net VBUS 24V amps {amps}A\nin: Wire\nin.P -- VBUS\nback: Wire\nback.P -- GND\nbulk: Tank\nbulk.P -- VBUS\nbulk.N -- GND\n"
    );
    s += "u: Chip\npw: Header4\npw.P1 -- V3\npw.P2 -- GND\npw.P3 -- V3\npw.P4 -- GND\n";
    for v in [12, 24, 36, 48] {
        s += &format!("u.P{v} -- V3\nV3 -- cs{v}: Cap(100nF) {{ near u.P{v} within 4mm }} -- GND\nu.P{} -- GND\n", v - 1);
    }
    for i in 0..phases {
        let p = |k: usize| 1 + 12 * i + k;
        s += &format!("net PH{i} amps {amps}A\nnet LOW{i} amps {amps}A\n");
        s += &format!("h{i}: Fet\nl{i}: Fet\nh{i}.D -- VBUS\nh{i}.S -- PH{i}\nl{i}.D -- PH{i}\nl{i}.S -- LOW{i}\n");
        s += &format!("LOW{i} -- r{i}: Shunt -- GND\nw{i}: Wire\nw{i}.P -- PH{i}\n");
        s += &format!("u.P{} -- rh{i}: Res(22) -- h{i}.G\nu.P{} -- rl{i}: Res(22) -- l{i}.G\n", p(0), p(1));
        s += &format!("u.P{} -- PH{i}\nu.P{} -- rf{i}: Res(100) -- LOW{i}\nu.P{} -- cf{i}: Cap(1nF) -- GND\n", p(2), p(3), p(3));
        s += &format!("u.P{} -- rd{i}: Res(1k) -- dl{i}: Led(green) -- GND\n", p(4));
        s += &format!("u.P{} -- GND\n", p(5));
        if senses {
            s += &format!("sense rf{i}.B at r{i}.A\nsense u.P{} at r{i}.B\n", p(5));
        }
        s += &format!("VBUS -- ca{i}: Cap(100nF) {{ near h{i}.D within 8mm }} -- GND\n");
    }
    let pins: String = (1..=48).map(|i| format!("pin {i} P{i} passive\n")).collect();
    let pads: String = (0..48)
        .map(|i| {
            let along = 0.5 * (f64::from(i % 12) - 5.5);
            let (x, y, w, h) =
                [(-4.25, -along, 1.5, 0.3), (along, -4.25, 0.3, 1.5), (4.25, along, 1.5, 0.3), (-along, 4.25, 0.3, 1.5)][(i / 12) as usize];
            format!("pad {} roundrect {w}mm x {h}mm at {x}mm {y}mm\n", i + 1)
        })
        .collect();
    let part = |name: &str, body: &str| {
        let class = if name == "Tank" { "capacitor" } else { "other" };
        format!("part {name} {{\nclass {class}\nbrief \"{name}\"\n{body}\n}}\n")
    };
    let parts = [
        part("Chip", &format!("{pins}footprint \"LQFP-48\" {{\n{pads}}}\nbody 7mm x 7mm x 1.4mm leads 1mm color \"#202020\"")),
        part(
            "Fet",
            "pin 1,2,3 S passive\npin 4 G passive\npin 5 D passive\nfootprint \"TDSON-8\" {\npad 1 rect 0.7mm x 0.9mm at -1.905mm -2.7mm\npad 2 rect 0.7mm x 0.9mm at -0.635mm -2.7mm\npad 3 rect 0.7mm x 0.9mm at 0.635mm -2.7mm\npad 4 rect 0.7mm x 0.9mm at 1.905mm -2.7mm\npad 5 rect 4.5mm x 4.4mm at 0mm 0.95mm\n}\nbody 5.15mm x 6.15mm x 1mm color \"#202020\"",
        ),
        part("Shunt", "pin 1 A passive\npin 2 B passive\nthrough A B\nfootprint \"R2512\" {\npad 1 rect 1.6mm x 3.4mm at -2.9mm 0mm\npad 2 rect 1.6mm x 3.4mm at 2.9mm 0mm\n}\nbody 6.3mm x 3.2mm x 0.6mm color \"#202020\""),
        part("Wire", "pin 1 P passive\nfootprint \"WIRE\" {\npad 1 tht circle 5mm x 5mm at 0mm 0mm drill 2.5mm\n}\nbody 4mm x 4mm x 2mm leads 3mm color \"#a0a0a0\""),
        part("Tank", "pin 1 P passive\npin 2 N passive\nfootprint \"CAP-D10\" {\npad 1 tht circle 2mm x 2mm at -2.5mm 0mm drill 1mm\npad 2 tht circle 2mm x 2mm at 2.5mm 0mm drill 1mm\n}\nbody 10mm x 10mm x 12mm leads 3mm color \"#202020\""),
    ]
    .concat();
    let size = 34.0 + 11.0 * phases as f64;
    let board = format!(
        "board {{ size {size}mm x {size}mm; corner 1mm; test-points none; layers {layers}\nrules {{ track 0.2mm; clearance 0.2mm; power-track 0.5mm; via 0.6mm drill 0.3mm }}\nplace pw edge left }}"
    );
    boards::device(&format!("use passive, connector/header, led/indicator\n{parts}\ndevice T {{\n{s}\n{board}\n}}"))
}

/// What is said about the copper of a net that carries a current from one pin to another: as `nihilo_physics` finds the current in the copper, which knows nothing
/// of how the router set areas aside.
fn heat_of(d: &Design, l: &Layout, net: NetId, from: PinRef, to: PinRef, amps: f64) -> Vec<Diag> {
    // Only supplies are looked at with stated currents.
    let mut d = d.clone();
    d.nets[net].kind = NetKind::Power;
    let loads = [(from, -amps), (to, amps)];
    let rails = nihilo_physics::rail_drop(&d, l, &loads).into_iter().filter(|r| r.net == net);
    // As the product judges a run: the board that is there cools the copper.
    let solved = Some(nihilo_physics::warmed_by(&d, l, net, &loads));
    let rails: Vec<RailDrop> = rails.map(|r| RailDrop { solved_kelvin: solved, ..r }).collect();
    assert!(!rails.is_empty(), "nothing carries the current of {}", d.nets[net].name);
    let report = PhysicsReport { rails, ..PhysicsReport::default() };
    nihilo_physics::findings(&d, &report).0.into_iter().filter(|f| f.code == "P003").collect()
}

fn pin(d: &Design, part: &str, name: &str) -> PinRef {
    let part = d.parts.iter().position(|p| p.path == part).unwrap();
    PinRef { part, pin: d.def(part).pins.iter().position(|p| p.name == name).unwrap() }
}

/// Half of the common transistors have drain pins of their own that touch the tab. Its vias keep
/// away from them, as from any pad where solder is needed.
#[test]
fn vias_of_a_tab_spare_the_pins_that_touch_it() {
    let parts = "net VIN 24V amps 10A\nnet OUT amps 10A\nnet GND ground\nin: Header4\nin.P1 -- VIN\nin.P2 -- VIN\nin.P3 -- GND\nin.P4 -- GND\nout: Header4\nout.P1 -- OUT\nout.P2 -- OUT\nout.P3 -- GND\nout.P4 -- GND\nq: Bsc014n06ns\nq.D -- VIN\nq.S -- OUT\nq.G -- r: Res(10k) -- OUT";
    let d = boards::device(&format!(
        "use passive, connector/header, transistor/mosfet\ndevice T {{\n{parts}\nboard {{ size 40mm x 30mm; layers 4; test-points none; rules {{ track 0.15mm; clearance 0.15mm; via 0.45mm drill 0.3mm }} }}\n}}"
    ));
    let l = layout(&d, &LayoutOptions { seed: 0, effort: 1 }).unwrap_or_else(|e| panic!("{}", e.0[0].message));
    let found: Vec<String> = drc(&d, &l).0.into_iter().filter(|f| f.code == "F018").map(|f| f.message).collect();
    assert!(found.is_empty(), "{found:#?}");
    let q = l.placements.iter().find(|p| d.parts[p.part].path == "q").unwrap();
    let tab = q.pads(d.footprint(q.part)).filter(|(pad, ..)| pad.num == "EP").map(|(pad, at, _)| (pad.w * pad.h, at));
    let (_, at) = tab.max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let within = l.vias.iter().filter(|v| (v.x_mm - at.0).abs() < 2.1 && (v.y_mm - at.1).abs() < 2.1).count();
    assert_eq!(within, 4 * 5, "one for each millimetre of 3.85 mm x 4.52 mm");
}

/// What the rule of the product refuses, whichever bridge carries all of the current.
fn too_hot(d: &Design, l: &Layout, phases: usize, amps: f64) -> Vec<String> {
    let mut hot: Vec<String> = Vec::new();
    for i in 0..phases {
        let of = |part: &str, name: &str| pin(d, &format!("{part}{i}"), name);
        let ways =
            [(pin(d, "in", "P"), of("h", "D")), (of("h", "S"), of("w", "P")), (of("l", "D"), of("w", "P")), (of("l", "S"), of("r", "A"))];
        for (from, to) in ways {
            let net = d.parts[from.part].pins[from.pin].unwrap();
            hot.extend(heat_of(d, l, net, from, to, amps).into_iter().filter(|f| f.severity == Severity::Error).map(|f| f.message));
        }
    }
    hot
}

/// Layers, bridges, amperes, and places that the product's own placer found, kept so that the
/// router is measured alone.
const BOARDS: [(u8, usize, f64, &str); 4] = [
    (4, 3, 4.0, include_str!("power/4-layers-3-bridges-4-amps.json")),
    (4, 3, 10.0, include_str!("power/4-layers-3-bridges-10-amps.json")),
    (2, 1, 3.0, include_str!("power/2-layers-1-bridges-3-amps.json")),
    (2, 1, 8.0, include_str!("power/2-layers-1-bridges-8-amps.json")),
];

/// `cargo test --release --test power places -- --ignored` writes the places anew.
#[test]
#[ignore = "writes files of this test"]
fn places() {
    for (layers, phases, amps, _) in BOARDS {
        let l = layout(&bridge(layers, phases, amps, false), &LayoutOptions { seed: 0, effort: 1 });
        let l = l.unwrap_or_else(|e| panic!("{}", e.0[0].message));
        let file = format!("tests/power/{layers}-layers-{phases}-bridges-{amps}-amps.json");
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
        std::fs::write(file, serde_json::to_string(&l.placements).unwrap()).unwrap();
    }
}

/// The placer keeps the ways of large currents free, and tries other places if the copper gets
/// too warm all the same. All of these did when it knew nothing of currents.
#[test]
fn places_leave_room_for_copper() {
    std::thread::scope(|s| {
        for seed in [0, 5, 6, 8] {
            s.spawn(move || {
                let d = bridge(2, 1, 8.0, true);
                let l = layout(&d, &LayoutOptions { seed, effort: 1 }).unwrap_or_else(|e| panic!("{}", e.0[0].message));
                assert!(l.unrouted.is_empty(), "{seed}: {:?}", l.unrouted);
                let hot = too_hot(&d, &l, 1, 8.0);
                assert!(hot.is_empty(), "{seed}: {hot:#?}");
            });
        }
    });
}

/// All of the current of a net does not go through a plug that is made for a part of it.
#[test]
fn a_small_plug_takes_a_small_current() {
    let hot = |most: Option<f64>| {
        let mut d = bridge(2, 1, 40.0, false);
        // The electrolytic becomes a plug: two holes of 1 mm.
        let plug = d.part_by_path("bulk").unwrap();
        let def = d.parts[plug].def;
        d.defs[def].class = PartClass::Connector;
        d.defs[def].pins[0].max_amps = most;
        let l = nihilo_fab::route(&d, serde_json::from_str(BOARDS[3].3).unwrap(), 0);
        remarks(&d, &l).0.into_iter().find(|f| f.code == "F029").and_then(|f| f.data["ways"].as_u64()).unwrap_or(0)
    };
    assert!(hot(Some(2.0)) < hot(None), "{} {}", hot(Some(2.0)), hot(None));
}

/// What is plugged in from outside has no pads, though it takes the current in the end: the board is
/// the same with it and without it, and so is what is said about its copper.
#[test]
fn what_is_plugged_in_has_no_copper() {
    let found = |plugged: bool, seed: u64| {
        let mut d = bridge(2, 1, 3.0, false);
        if plugged {
            let net = d.nets.iter().position(|n| n.name == "PH0").unwrap();
            let fet = d.nets[net].pins[0];
            let mut def = d.def(fet.part).clone();
            (def.class, def.footprints) = (PartClass::Harness, Vec::new());
            d.defs.push(def);
            let motor = Part { path: "motor".into(), def: d.defs.len() - 1, ..d.parts[fet.part].clone() };
            d.nets[net].pins.push(PinRef { part: d.parts.len(), pin: fet.pin });
            d.parts.push(motor);
        }
        let l = layout(&d, &LayoutOptions { seed, effort: 1 }).unwrap_or_else(|e| panic!("{}", e.0[0].message));
        assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
        remarks(&d, &l).0.into_iter().filter(|f| f.code == "F029").map(|f| f.message).collect::<Vec<_>>()
    };
    // One board with a narrow place in the copper, and one without.
    for seed in [0, 2] {
        assert_eq!(found(true, seed), found(false, seed), "seed {seed}");
    }
    assert_eq!(found(true, 2), [""; 0]);
}

/// A chip that switches 2.5 A through pads of 0.7 square millimetres each, between two terminals.
/// `volts` stands after the current of both nets.
fn small_switch(volts: &str) -> Design {
    let parts = "a: Screw2\na.P1 -- VIN\na.P2 -- GND\nb: Screw2\nb.P1 -- OUT\nb.P2 -- GND\nu: Tps259474\nu.IN -- VIN\nu.OUT -- OUT\nu.GND -- GND\nu.PGTH -- GND\nu.OVLO -- GND\nVIN -- up: Res(1M) -- u.EN_UVLO\nu.ILM -- limit: Res(1.5k) -- GND\nu.ITIMER -- timer: Cap(22nF) -- GND\nVIN -- cin: Cap(1uF, 50V) -- GND\nOUT -- led: Res(10k) -- shown: Led(green) -- GND";
    boards::device(&format!(
        "use passive, connector/screw-terminal, power/tps259474, led/indicator\ndevice T {{\nnet VIN amps 2.5A{volts}\nnet OUT amps 2.5A{volts}\nnet GND ground\n{parts}\nboard {{ size 40mm x 30mm; layers 2; test-points none }}\n}}"
    ))
}

/// The current decides about the copper, whether the source says a voltage or not, also where it
/// ends at a chip with small pads.
#[test]
fn a_current_gets_its_copper_without_a_voltage() {
    let [mut told, silent] = [" volts 14V", ""].map(small_switch);
    // As `net VIN 14V amps 2.5A` says it.
    for net in &mut told.nets {
        if net.class.amps.is_some() {
            (net.kind, net.volts) = (NetKind::Power, Some(14.0));
        }
    }
    let placed = layout(&silent, &LayoutOptions { seed: 0, effort: 1 }).unwrap_or_else(|e| panic!("{}", e.0[0].message));
    let copper = |d: &Design| {
        let l = nihilo_fab::route(d, placed.placements.clone(), 0);
        assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
        for (from, to) in [(pin(d, "a", "P1"), pin(d, "u", "IN")), (pin(d, "u", "OUT"), pin(d, "b", "P1"))] {
            let net = d.parts[from.part].pins[from.pin].unwrap();
            let hot = heat_of(d, &l, net, from, to, 2.5);
            assert!(hot.iter().all(|f| f.severity != Severity::Error), "{hot:#?}");
        }
        serde_json::to_string(&(l.tracks, l.vias, l.pours)).unwrap()
    };
    assert_eq!(copper(&told), copper(&silent));
}

/// Copper too thin for what the source says is told, also where the current ends at small pads.
#[test]
fn thin_copper_to_a_small_chip_is_told() {
    let d = small_switch("");
    let mut thin = d.clone();
    thin.nets.iter_mut().for_each(|n| n.class.amps = None);
    let l = layout(&thin, &LayoutOptions { seed: 0, effort: 1 }).unwrap_or_else(|e| panic!("{}", e.0[0].message));
    let told = remarks(&d, &l).0.into_iter().find(|f| f.code == "F029");
    // 25 K by the physics: more than the 10 K from which it speaks, less than the 30 K of an error.
    let (severity, rise) = told.map(|f| (f.severity, f.data["rise_kelvin"].as_f64().unwrap())).expect("2.5 A in tracks for signals");
    assert!(severity == Severity::Note && (10.0..30.0).contains(&rise), "{severity:?} {rise}");
}

/// More than there is room for: it is told why the search goes on, and in the end that it was in
/// vain. A net that carries little is no reason for either.
#[test]
fn what_does_not_fit_is_told() {
    // On a slow machine it also says that it is alive.
    let is_reason = |what: &str| !what.contains(" attempts done, ");
    let try_with = |amps: f64| {
        let d = bridge(2, 1, amps, false);
        let mut said = Vec::new();
        let l = layout_for(&d, &Shown::default(), &LayoutOptions { seed: 0, effort: 1 }, &mut |what| {
            if is_reason(what) {
                said.push(what.to_string());
            }
        })
        .unwrap();
        let warm = remarks(&d, &l).0.into_iter().find(|f| f.code == "F029");
        (said, warm.map(|f| (f.severity, f.message)))
    };
    assert_eq!(try_with(0.5), (Vec::new(), None));
    let (said, warm) = try_with(60.0);
    let ends = ["; trying other places, 1 to 4 of 12", "; trying other places, 5 to 8 of 12", "; trying other places, 9 to 12 of 12"];
    let last: Vec<&String> = said.iter().filter(|s| s.contains("trying other places")).collect();
    assert!(last.len() == 3 && last.iter().zip(ends).all(|(s, end)| s.ends_with(end)), "{said:#?}");
    let (severity, message) = warm.expect("60 A are too much");
    assert!(severity == Severity::Warning && message.starts_with("with all that `amps` says, copper of"), "{message}");
}

/// The same boards with places of the product's own placer, six of each. They judge both:
/// `cargo test --release --test power campaign -- --ignored --nocapture`; `POWER_FIRST` and
/// `POWER_SEEDS` choose others, `POWER_AMPS=15` two bridges for so much.
#[test]
#[ignore = "takes minutes; run it by hand after changes"]
fn campaign() {
    let number = |name: &str, otherwise: u64| std::env::var(name).map_or(otherwise, |n| n.parse().unwrap());
    let first = number("POWER_FIRST", 0);
    let (mut hot, mut open, mut faulty, mut boards) = (0, 0, 0, 0);
    let mut boards_of: Vec<(u8, usize, f64)> = BOARDS.iter().map(|b| (b.0, b.1, b.2)).collect();
    if let Ok(amps) = std::env::var("POWER_AMPS") {
        boards_of = [2, 4].map(|layers| (layers, 2, amps.parse().unwrap())).to_vec();
    }
    for (layers, phases, amps) in boards_of {
        for seed in first..first + number("POWER_SEEDS", 6) {
            let d = bridge(layers, phases, amps, true);
            let start = std::time::Instant::now();
            let l = layout(&d, &LayoutOptions { seed, effort: 1 }).unwrap_or_else(|e| panic!("{}", e.0[0].message));
            let seconds = start.elapsed().as_secs_f64();
            let found = too_hot(&d, &l, phases, amps);
            let mm: f64 = l.tracks.iter().map(|t| (t.from.0 - t.to.0).hypot(t.from.1 - t.to.1)).sum();
            println!(
                "{layers} layers, {phases} x {amps} A, {seed}: {} open, {} hot, {mm:.0} mm, {seconds:.1} s",
                l.unrouted.len(),
                found.len()
            );
            found.iter().for_each(|f| println!("     {f}"));
            let wrong: Vec<_> = drc(&d, &l).0.into_iter().filter(|x| x.severity == Severity::Error && x.code != "F002").collect();
            wrong.iter().for_each(|f| println!("     {} {}", f.code, f.message));
            faulty += usize::from(!wrong.is_empty());
            hot += usize::from(!found.is_empty());
            open += usize::from(!l.unrouted.is_empty());
            boards += 1;
        }
    }
    println!("{boards} boards: {hot} too hot, {open} with open connections, {faulty} with other faults");
}

/// No copper and no via gets too hot by the rule of the product (P003), whichever bridge carries
/// all of the current. Pins that measure at the shunts have a way of their own there, `drc` sees
/// to that, and nothing else is wrong with the board.
#[test]
fn currents_get_areas() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("route-power");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::thread::scope(|s| {
        for (layers, phases, amps, places) in BOARDS {
            let dir = &dir;
            s.spawn(move || {
                let name = format!("{phases} bridges of {amps} A on {layers} layers");
                let d = bridge(layers, phases, amps, true);
                let l = route_cool(&d, serde_json::from_str(places).unwrap(), 0);
                let file = name.replace(' ', "-") + ".json";
                std::fs::write(dir.join(file), paper::numbers(&d, &l).to_string()).unwrap();
                assert!(l.unrouted.is_empty(), "{name}: {:?}", l.unrouted);
                let found = audit::audit(&d, &l);
                assert!(found.is_empty(), "{name}: {found:#?}");
                let wrong: Vec<_> = drc(&d, &l).0.into_iter().filter(|x| x.severity == Severity::Error).map(|x| x.message).collect();
                assert!(wrong.is_empty(), "{name}: {wrong:#?}");
                let hot = too_hot(&d, &l, phases, amps);
                assert!(hot.is_empty(), "{name}: {hot:#?}");
            });
        }
    });
    for (name, found) in paper::kicad(&dir).into_iter().flatten() {
        assert!(found.is_empty(), "KiCad on {name}: {found:#?}");
    }
}

/// At 48 V copper outside keeps 0.3 mm (IPC-2221, table 6-1) where 0.2 mm do for everybody else,
/// but at the pins of a chip that stand closer. How far parts are apart is up to the placer.
/// Pins that measure at a shunt keep it as well, on their way out of its pad and everywhere else.
#[test]
fn high_volts_get_their_distance() {
    std::thread::scope(|s| {
        for (layers, phases, amps, places) in BOARDS {
            s.spawn(move || {
                let mut d = bridge(layers, phases, amps, true);
                for n in d.nets.iter_mut().filter(|n| ["VBUS", "PH", "LOW"].iter().any(|x| n.name.starts_with(x))) {
                    n.volts = Some(48.0);
                }
                let l = route_cool(&d, serde_json::from_str(places).unwrap(), 0);
                assert!(l.unrouted.is_empty(), "{layers} layers, {amps} A: {:?}", l.unrouted);
                let two_pads = |f: &Diag| f.message.matches("pad ").count() == 2;
                let found: Vec<String> =
                    drc(&d, &l).0.into_iter().filter(|f| f.severity == Severity::Error && !two_pads(f)).map(|f| f.message).collect();
                assert!(found.is_empty(), "{layers} layers, {amps} A: {found:#?}");
            });
        }
    });
}
