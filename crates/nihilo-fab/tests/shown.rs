//! Boards of which the source says no current: the runs show it, and the board has to carry it.

#[path = "route/boards.rs"]
#[allow(dead_code)]
mod boards;

use nihilo_fab::{Heard, LayoutOptions, Most, Shown, drc, layout_for, layout_heard};
use nihilo_ir::*;
use nihilo_physics::{findings, rails, shunts, spacings, warmed};

const AMPS: f64 = 15.0;

/// Two bridges at 12 V with a load between them, a shunt of 2 mohm below each and an amplifier that
/// listens to both. Nothing in it says how much flows or how wide a track has to be.
fn bridges(layers: u8, copper_um: u32) -> Design {
    let part = |name: &str, class: &str, body: &str| format!("part {name} {{\nclass {class}\nbrief \"{name}\"\n{body}\n}}\n");
    let parts = [
        part(
            "Shunt",
            "resistor",
            "pin 1 A passive\npin 2 B passive\nthrough A B\nmodel { resistor r A B ohms 2mohm }\nfootprint \"R2512\" {\npad 1 rect 1.6mm x 3.4mm at -2.9mm 0mm\npad 2 rect 1.6mm x 3.4mm at 2.9mm 0mm\n}\nbody 6.3mm x 3.2mm x 0.6mm color \"#202020\"",
        ),
        part(
            "Wire",
            "connector",
            "pin 1 P passive\nfootprint \"WIRE\" {\npad 1 tht circle 5mm x 5mm at 0mm 0mm drill 2.5mm\n}\nbody 4mm x 4mm x 2mm leads 3mm color \"#a0a0a0\"",
        ),
        part(
            "Tank",
            "capacitor",
            "pin 1 P passive\npin 2 N passive\nmodel { capacitor c P N farads 470uF }\nfootprint \"CAP-D10\" {\npad 1 tht circle 2mm x 2mm at -2.5mm 0mm drill 1mm\npad 2 tht circle 2mm x 2mm at 2.5mm 0mm drill 1mm\n}\nbody 10mm x 10mm x 12mm leads 3mm color \"#202020\"",
        ),
        part(
            "Amp",
            "logic",
            "pin 1 OUT0 passive\npin 2 N0 analog\npin 3 P0 analog\npin 4 GND ground\npin 5 P1 analog\npin 6 N1 analog\npin 7 OUT1 passive\npin 8 VCC power-in\nfootprint \"SOIC-8\" {\npad 1 rect 0.6mm x 1.55mm at -1.905mm 2.7mm\npad 2 rect 0.6mm x 1.55mm at -0.635mm 2.7mm\npad 3 rect 0.6mm x 1.55mm at 0.635mm 2.7mm\npad 4 rect 0.6mm x 1.55mm at 1.905mm 2.7mm\npad 5 rect 0.6mm x 1.55mm at 1.905mm -2.7mm\npad 6 rect 0.6mm x 1.55mm at 0.635mm -2.7mm\npad 7 rect 0.6mm x 1.55mm at -0.635mm -2.7mm\npad 8 rect 0.6mm x 1.55mm at -1.905mm -2.7mm\n}\nbody 5mm x 4mm x 1.5mm leads 1mm color \"#202020\"",
        ),
    ]
    .concat();
    let mut s = String::from(
        "net VBUS 12V\nnet V3 3.3V\nnet GND ground\nin: Wire\nin.P -- VBUS\nback: Wire\nback.P -- GND\nbulk: Tank\nbulk.P -- VBUS\nbulk.N -- GND\n\
         u: Amp\nu.VCC -- V3\nu.GND -- GND\nV3 -- cu: Cap(100nF) -- GND\nk: Header4\nm: Header4\nk.P1 -- V3\nk.P2 -- GND\nk.P3 -- u.OUT0\nk.P4 -- u.OUT1\n",
    );
    for i in 0..2 {
        s += &format!("net PH{i}\nnet LOW{i}\nh{i}: Bsc014n04ls\nl{i}: Bsc014n04ls\nr{i}: Shunt\nw{i}: Wire\nw{i}.P -- PH{i}\n");
        s += &format!("h{i}.D -- VBUS\nh{i}.S -- PH{i}\nl{i}.D -- PH{i}\nl{i}.S -- LOW{i}\nr{i}.A -- LOW{i}\nr{i}.B -- GND\n");
        s += &format!("m.P{} -- rh{i}: Res(22) -- h{i}.G\nm.P{} -- rl{i}: Res(22) -- l{i}.G\n", 1 + 2 * i, 2 + 2 * i);
        s += &format!("u.P{i} -- LOW{i}\nu.N{i} -- GND\nsense u.P{i} at r{i}.A\nsense u.N{i} at r{i}.B\n");
        s += &format!("VBUS -- ca{i}: Cap(100nF) -- GND\n");
    }
    let board = format!(
        "board {{ size 60mm x 50mm; corner 1mm; test-points none; layers {layers}; copper {copper_um}um\nplace k edge left; place m edge left }}"
    );
    boards::device(&format!("use passive, connector/header, transistor/mosfet\n{parts}\ndevice T {{\n{s}\n{board}\n}}"))
}

/// These parts carry the current, all others nothing.
fn run(d: &Design, on: &[&str]) -> SimReport {
    let mut node = NodeReport {
        parts: vec![PartStress::default(); d.parts.len()],
        nets: vec![NetStress::default(); d.nets.len()],
        ..NodeReport::default()
    };
    for path in on {
        node.parts[d.part_by_path(path).unwrap()].avg_amps = AMPS;
    }
    SimReport {
        scenario: on.concat(),
        fidelity: Fidelity::Exact,
        passed: true,
        seconds: 5.0,
        host_seconds: 0.0,
        checks: Vec::new(),
        nodes: vec![node],
    }
}

/// The load is driven one way and the other.
fn runs(d: &Design) -> Vec<SimReport> {
    vec![run(d, &["h0", "l1", "r1"]), run(d, &["h1", "l0", "r0"])]
}

/// What is wrong with the board that comes out, by the rules and by the physics.
fn wrong(layers: u8, copper_um: u32, seed: u64) -> Vec<String> {
    let d = bridges(layers, copper_um);
    let runs = runs(&d);
    let shown = Shown::by(&d, &runs);
    let of = |name: &str| shown.nets.iter().find(|(n, _)| d.nets[*n].name == name).map(|x| x.1);
    assert_eq!(["VBUS", "PH0", "PH1", "LOW0", "LOW1", "V3"].map(of), [Some(AMPS), Some(AMPS), Some(AMPS), Some(AMPS), Some(AMPS), None]);
    let start = std::time::Instant::now();
    let l = layout_for(&d, &shown, &LayoutOptions { seed, effort: 1 }, &mut |_| {}).unwrap_or_else(|e| panic!("{}", e.0[0].message));
    let report =
        PhysicsReport { rails: warmed(&d, &l, &runs, rails(&d, &l, &runs)), shunts: shunts(&d, &l, &runs), ..PhysicsReport::default() };
    assert_eq!(report.shunts.len(), 2, "somebody listens to both");
    let errors: Vec<String> = report.shunts.iter().map(|s| format!("{:.2} %", 100.0 * s.error())).collect();
    println!(
        "{layers} layers, {copper_um} um, {seed}: {} open, shunts {}, {:.0} s",
        l.unrouted.len(),
        errors.join(" "),
        start.elapsed().as_secs_f64()
    );
    // The rules judge what was laid for these currents. Without them they ask for spokes.
    let blind = drc(&d, &l).0;
    assert!(blind.iter().any(|f| f.code == "F017" && f.message.contains("VBUS")), "{blind:?}");
    let mut found = drc(&shown.stated(&d), &l);
    found.extend(findings(&d, &report));
    let bad = |f: &Diag| f.severity == Severity::Error || f.code == "P008";
    found.0.into_iter().filter(bad).map(|f| format!("{} {}", f.code, f.message)).collect()
}

/// The copper gets no more than 30 K warmer than the board (P003), and what it adds to the voltage
/// of the shunts is too little to speak of (P008).
#[test]
fn a_run_tells_what_flows() {
    std::thread::scope(|s| {
        for (layers, copper_um, seed) in [(2, 35, 3), (4, 70, 0)] {
            s.spawn(move || {
                let found = wrong(layers, copper_um, seed);
                assert!(found.is_empty(), "{layers} layers: {found:#?}");
            });
        }
    });
}

/// The source says 24 V of the supply and nothing of the bridges, and a run shows more: tracks and
/// areas keep the distance of that.
#[test]
fn a_run_tells_of_high_volts() {
    std::thread::scope(|s| {
        for (layers, seed) in [(2, 2), (4, 0)] {
            s.spawn(move || {
                let d = bridges(layers, 70);
                let mut runs = runs(&d);
                let high = ["VBUS", "PH0", "PH1"].map(|n| d.net_by_name(n).unwrap());
                runs.iter_mut().for_each(|r| high.iter().for_each(|n| r.nodes[0].nets[*n].max_volts = 47.3));
                let shown = Shown::by(&d, &runs);
                let mut nets = high.map(|n| (n, 48.0));
                nets.sort_by_key(|n| n.0);
                assert_eq!(shown.volts, nets);
                let l = layout_for(&d, &shown, &LayoutOptions { seed, effort: 1 }, &mut |_| {}).unwrap();
                assert!(l.unrouted.is_empty(), "{layers} layers: {:?}", l.unrouted);
                let close: Vec<_> = spacings(&d, &l, &runs).into_iter().filter(|x| !x.bare).collect();
                assert!(close.is_empty(), "{layers} layers: {close:?}");
            });
        }
    });
}

/// A supply that goes through the board to a motor, with the bench on both plugs as in a scenario.
const STRIP: &str = "use connector/screw-terminal, world/bench-supply, world/bench-load, passive
device Strip {
    net VIN 12V; net GND ground
    in: Screw2; out: Screw2; in.P1 -- VIN; in.P2 -- GND; out.P1 -- VIN; out.P2 -- GND
    VIN -- c: Cap(100nF) -- GND
    harness {
        supply: BenchSupply; supply.P -- in.P1; supply.N -- in.P2
        motor: BenchLoad; motor.P -- out.P1; motor.N -- out.P2
    }
    board { size 40mm x 30mm; test-points none; place in edge left; place out edge right }
}";

/// Without what the run shows the way to the motor is a track, and it gets too hot. What needs no
/// more than a track changes nothing at all.
#[test]
fn ten_amps_nobody_wrote_down() {
    let d = boards::device(STRIP);
    let o = LayoutOptions { seed: 1, effort: 1 };
    for (amps, too_hot) in [(10.0, true), (0.5, false)] {
        let mut run = run(&d, &["supply", "motor"]);
        run.nodes[0].parts.iter_mut().filter(|p| p.avg_amps > 0.0).for_each(|p| p.avg_amps = amps);
        let shown = Shown::by(&d, std::slice::from_ref(&run));
        let vin = d.net_by_name("VIN").unwrap();
        assert_eq!(shown.nets, if too_hot { vec![(vin, amps)] } else { Vec::new() });
        let [blind, seeing] = [&Shown::default(), &shown].map(|s| layout_for(&d, s, &o, &mut |_| {}).unwrap());
        let hot = |l: &Layout| {
            let rails = warmed(&d, l, std::slice::from_ref(&run), rails(&d, l, std::slice::from_ref(&run)));
            let found = findings(&d, &PhysicsReport { rails, ..PhysicsReport::default() }).0;
            found.iter().any(|f| f.code == "P003" && f.severity == Severity::Error)
        };
        assert_eq!((hot(&blind), hot(&seeing)), (too_hot, false), "{amps} A");
        let same = serde_json::to_string(&blind).unwrap() == serde_json::to_string(&seeing).unwrap();
        assert_eq!(same, !too_hot, "{amps} A");
    }
}

/// Two supplies cross on their way through a narrow board, and what they feed gives back through ground between them.
fn crossing(high: f64, apart: f64) -> Design {
    let plug = format!(
        "part Plug {{\nclass connector\nbrief \"a plug\"\npin 1 P passive\npin 2 G passive\npin 3 Q passive\nfootprint \"PLUG\" {{\n\
         pad 1 tht circle 2.8mm x 2.8mm at 0mm {apart}mm drill 1.6mm\npad 2 tht circle 2.8mm x 2.8mm at 0mm 0mm drill 1.6mm\n\
         pad 3 tht circle 2.8mm x 2.8mm at 0mm -{apart}mm drill 1.6mm\n}}\nbody 3mm x 12mm x 8mm leads 3mm color \"#a0a0a0\"\n}}\n"
    );
    boards::device(&format!(
        "use passive, world/bench-supply, world/bench-load\n{plug}device Crossing {{\nnet A 12V; net B 14V; net GND ground\n\
         in: Plug; in.P -- A; in.G -- GND; in.Q -- B\nout: Plug; out.P -- B; out.G -- GND; out.Q -- A\n\
         A -- ca: Cap(100nF) -- GND\nB -- cb: Cap(100nF) -- GND\n\
         harness {{\nsa: BenchSupply; sa.P -- in.P; sa.N -- in.G\nsb: BenchSupply; sb.P -- in.Q; sb.N -- in.G\n\
         la: BenchLoad; la.P -- out.Q; la.N -- out.G\nlb: BenchLoad; lb.P -- out.P; lb.N -- out.G\n}}\n\
         board {{ size 50mm x {high}mm; test-points none; place in at 4mm {0}mm; place out at 46mm {0}mm }}\n}}",
        high / 2.0
    ))
}

/// The supplies set wide areas aside, and ground was poured into what they left: a neck through which all of its current went, and nobody saw
/// it before the finished board was judged.
#[test]
fn ground_gets_no_neck() {
    let o = LayoutOptions { seed: 0, effort: 1 };
    // What the copper of ground carries at its narrowest, in amperes per millimetre, and how warm it gets.
    let laid = |high: f64, amps: f64| {
        let d = crossing(high, 5.0);
        let mut run = run(&d, &["sa", "sb", "la", "lb"]);
        run.nodes[0].parts.iter_mut().filter(|p| p.avg_amps > 0.0).for_each(|p| p.avg_amps = amps);
        let shown = Shown::by(&d, std::slice::from_ref(&run));
        let part = |path: &str| shown.ground.iter().find(|m| m.part == d.part_by_path(path).unwrap()).map(|m| m.amps.abs());
        assert_eq!((part("in"), part("out"), shown.ground.len()), (Some(2.0 * amps), Some(2.0 * amps), 2));
        [Shown { ground: Vec::new(), ..shown.clone() }, shown].map(|s| {
            let l = layout_for(&d, &s, &o, &mut |_| {}).unwrap_or_else(|e| panic!("{}", e.0[0].message));
            assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
            let rails = warmed(&d, &l, std::slice::from_ref(&run), rails(&d, &l, std::slice::from_ref(&run)));
            let ground = rails.iter().find(|r| r.net == d.ground).unwrap();
            println!("{high} mm, {amps} A: {:.1} A/mm, {:.0} K", ground.amps_per_mm, ground.solved_kelvin.unwrap_or(0.0));
            (serde_json::to_string(&l).unwrap(), ground.amps_per_mm, ground.solved_kelvin.unwrap_or(0.0))
        })
    };
    let [blind, seeing] = laid(16.0, 9.0);
    assert!(blind.1 > 20.0 && seeing.1 < 5.0 && seeing.2 < blind.2 / 4.0, "{:?} {:?}", (blind.1, blind.2), (seeing.1, seeing.2));
    // Where ground stays cool the board is the same as before.
    let [blind, seeing] = laid(24.0, 7.0);
    assert!(blind.0 == seeing.0, "another board");
}

/// The scenarios of a board alone leave the motors off that its machine drives. What the source states of the nets beside ground flows back
/// through it all the same.
#[test]
fn ground_is_held_to_what_the_nets_beside_it_state() {
    let mut d = crossing(16.0, 5.0);
    let mut full = run(&d, &["sa", "sb", "la", "lb"]);
    full.nodes[0].parts.iter_mut().filter(|p| p.avg_amps > 0.0).for_each(|p| p.avg_amps = 9.0);
    for net in ["A", "B"] {
        let net = d.net_by_name(net).unwrap();
        d.nets[net].class.amps = Some(9.0);
    }
    let mut idle = full.clone();
    idle.nodes[0].parts.iter_mut().for_each(|p| p.avg_amps = 0.0);
    let shown = Shown::by(&d, &[idle]);
    assert!(shown.ground.is_empty(), "{:?}", shown.ground);
    let mut told = Vec::new();
    let l = layout_for(&d, &shown, &LayoutOptions { seed: 0, effort: 1 }, &mut |what| told.push(what.to_string())).unwrap();
    assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
    assert!(told.iter().any(|x| x.contains("GND carries 18A by what the source states of the nets beside it")), "{told:?}");
    let full = std::slice::from_ref(&full);
    let rails = warmed(&d, &l, full, rails(&d, &l, full));
    let ground = rails.iter().find(|r| r.net == d.ground).unwrap();
    assert!(ground.amps_per_mm < 5.0, "{} A/mm", ground.amps_per_mm);
}

/// Whoever waits sees a board with all parts and tracks before the last one is there, and to look on changes nothing.
#[test]
fn the_best_board_so_far_is_shown() {
    let (d, o) = (crossing(16.0, 5.0), LayoutOptions { seed: 0, effort: 2 });
    let mut seen = Vec::new();
    let hear = &mut |heard: Heard| {
        if let Heard::Board(l) = heard {
            seen.push(l.clone());
        }
    };
    let last = layout_heard(&d, &Shown::default(), &o, hear).unwrap();
    assert!(seen.iter().all(|l| l.placements.len() == last.placements.len() && !l.tracks.is_empty()) && !seen.is_empty());
    assert!(last == layout_for(&d, &Shown::default(), &o, &mut |_| {}).unwrap(), "another board");
}

/// Two bridges for a motor of 1.5 A each on a cell of 2 A, and a seat with pads on ground through which nothing flows.
#[test]
fn ground_carries_what_the_cell_can_give() {
    let d = boards::device(
        "use connector/screw-terminal, passive
        part Bridge { class other\nbrief \"a bridge\"\npin 1 VM power-in\npin 2 OUT passive\npin 3 GND ground\nfootprint \"BR\" {
            pad 1 rect 0.5mm x 0.3mm at -3mm 0mm\npad 2 rect 0.5mm x 0.3mm at 3mm 0mm\npad 3 rect 1.6mm x 1.6mm at 0mm 0mm }
            body 8mm x 3mm x 1mm color \"#202020\" }
        part Seat { class other\nbrief \"a seat\"\npin 1 H passive\nfootprint \"SEAT\" { pad 1 tht circle 5mm x 5mm at 0mm 0mm drill 3mm }
            body 5mm x 5mm x 2mm leads 3mm color \"#202020\" }
        device Car {
            net BATT 3.7V amps 2A; net ML amps 1.5A; net MR amps 1.5A; net GND ground
            jbat: Screw2; jbat.P1 -- BATT; jbat.P2 -- GND
            bl: Bridge; bl.VM -- BATT; bl.GND -- GND; br: Bridge; br.VM -- BATT; br.GND -- GND
            motors: Screw2; bl.OUT -- ML -- motors.P1; br.OUT -- MR -- motors.P2
            BATT -- c: Cap(100nF) -- GND
            seat: Seat; seat.H -- GND
            board { size 50mm x 36mm; test-points none; place jbat edge left; place motors edge right }
        }",
    );
    let l = layout_for(&d, &Shown::default(), &LayoutOptions { seed: 0, effort: 1 }, &mut |_| {}).unwrap();
    let of = |shown: &Shown| nihilo_fab::said_of_ground(&d, shown, &l);
    let said = of(&Shown::default()).expect("the source states enough");
    assert!((said.amps, said.seen_amps) == (2.0, 0.0) && said.rail.net == d.ground && said.rail.amps_per_mm > 0.0, "{said:?}");
    let told = nihilo_fab::silent_ground(&d, &Shown::default()).expect("a note");
    assert!(told.help.as_ref().unwrap().starts_with("the board is held to 2A there"), "{told:?}");
    // Runs that show more count instead, and those that show less do not.
    let part = |path: &str| d.part_by_path(path).unwrap();
    let ran = |amps: f64| {
        let ground = [("jbat", -amps), ("bl", amps)].map(|(path, amps)| Most { net: d.ground, part: part(path), amps });
        Shown { ground: ground.to_vec(), ..Shown::default() }
    };
    assert!(of(&ran(2.8)).is_none() && nihilo_fab::silent_ground(&d, &ran(2.8)).is_none());
    assert!(of(&ran(0.6)).is_some_and(|r| (r.amps, r.seen_amps) == (2.0, 0.6)) && nihilo_fab::silent_ground(&d, &ran(0.6)).is_some());
    // What the source states of ground itself counts before what follows from the others.
    let mut own = d.clone();
    own.nets[d.ground].class.amps = Some(3.0);
    assert!(nihilo_fab::silent_ground(&own, &Shown::default()).is_none());
    assert!(nihilo_fab::said_of_ground(&own, &ran(0.6), &l).is_some() && nihilo_fab::said_of_ground(&own, &ran(3.5), &l).is_none());
}

/// Two holes of one part, for the wire of a cell and for that of a load: 8 A go from the one to the other, and a track of 0.4 mm led there.
#[test]
fn two_holes_of_one_part_are_two_places() {
    let source = |load: &str| {
        format!(
            "use passive/shunt, battery/cells, world/bench-load
            part Holes {{ class test-point\nbrief \"holes for wires\"\npin 1 BP passive\npin 2 BM passive\npin 3 LM passive\npin 4 LP passive
                footprint \"HOLES\" {{ pad 1 tht circle 3.2mm x 3.2mm at -7.5mm 0mm drill 1.7mm\npad 2 tht circle 3.2mm x 3.2mm at -2.5mm 0mm drill 1.7mm
                    pad 3 tht circle 3.2mm x 3.2mm at 2.5mm 0mm drill 1.7mm\npad 4 tht circle 3.2mm x 3.2mm at 7.5mm 0mm drill 1.7mm }}
                body 15mm x 0.4mm x 0.05mm leads 2mm color \"#a0a0a0\" }}
            device Holed {{
                net GND ground; net BM amps 8A; net BP 4V amps 8A
                holes: Holes; holes.BP -- BP; holes.BM -- BM; holes.LM -- GND; holes.LP -- BP
                shunt: Shunt2m; shunt.A -- BM; shunt.B -- GND
                cell: Inr18650P30b; cell.PLUS -- BP; cell.MINUS -- BM
                harness {{ load: BenchLoad; load.P -- {load}; load.N -- holes.LM }}
                board {{ size 30mm x 50mm; test-points none; copper 70um; place holes at 15mm 40mm; place shunt at 15mm 45mm }}
            }}"
        )
    };
    let d = boards::device(&source("holes.LP"));
    let l = layout_for(&d, &Shown::default(), &LayoutOptions { seed: 0, effort: 1 }, &mut |_| {}).unwrap();
    assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
    let pin =
        |name: &str| PinRef { part: d.part_by_path("holes").unwrap(), pin: d.def(d.part_by_path("holes").unwrap()).pin(name).unwrap() };
    let rail = nihilo_physics::rail_drop(&d, &l, &[(pin("LP"), 8.0), (pin("BP"), -8.0)])
        .into_iter()
        .find(|r| r.net == d.net_by_name("BP").unwrap())
        .unwrap();
    // 8 A over 3 mm are 2.7 A/mm; over the one track it was 23.
    assert!(rail.amps_per_mm < 6.0, "{} A/mm", rail.amps_per_mm);
}

/// The source says what a net carries that ends in ground, and nothing of ground.
#[test]
fn silent_ground_is_named() {
    let with = |ground: &str, amps: &str, r: &str| {
        let source = format!(
            "use passive, connector/screw-terminal, diode/tvs
            part Shunt {{ class resistor\nbrief \"Shunt\"\npin 1 A passive\npin 2 B passive\nthrough A B\nmodel {{ resistor r A B ohms 2mohm }}\nfootprint \"R2512\" {{\npad 1 rect 1.6mm x 3.4mm at -2.9mm 0mm\npad 2 rect 1.6mm x 3.4mm at 2.9mm 0mm\n}}\nbody 6.3mm x 3.2mm x 0.6mm color \"#202020\" }}
            device Low {{
                net VIN 12V
                net LOW amps {amps}
                net GND ground{ground}
                in: Screw2; in.P1 -- LOW; in.P2 -- GND
                {r}
                VIN -- c: Cap(100nF) -- GND
                VIN -- p: Res(1k) -- LOW
                board {{ size 40mm x 30mm; test-points none }}
            }}"
        );
        nihilo_fab::silent_ground(&boards::device(&source), &Shown::default())
    };
    let of = |ground: &str, amps: &str| with(ground, amps, "r: Shunt; r.A -- LOW; r.B -- GND");
    let told = of("", "12A").expect("a note");
    assert!(
        told.code == "F035" && told.message.contains("GND") && told.message.contains("through r up to 12A") && told.message.contains("LOW"),
        "{told:?}"
    );
    assert!(told.help.as_ref().unwrap().contains("`net GND ground amps 12A`"), "{told:?}");
    assert!(of(" amps 12A", "12A").is_none() && of("", "200mA").is_none());
    // What clamps a surge passes nothing for good: there it is the plug.
    let told = with("", "12A", "LOW -- r: Tvs(mpn: \"SMBJ24A\") -- GND").expect("a note");
    assert!(told.message.contains("through in up to 12A"), "{told:?}");
}

/// The larger of what the source says and of what a run shows counts.
#[test]
fn a_stated_current_is_a_least() {
    for (said, wanted) in [("4A", Some(10.0)), ("20A", None)] {
        let d = boards::device(&STRIP.replace("VIN 12V", &format!("VIN 12V amps {said}")));
        let mut run = run(&d, &["supply", "motor"]);
        run.nodes[0].parts.iter_mut().filter(|p| p.avg_amps > 0.0).for_each(|p| p.avg_amps = 10.0);
        let shown = Shown::by(&d, &[run]);
        assert_eq!((shown.nets.first().map(|n| n.1), shown.most.len()), (wanted, 0), "{said}");
    }
}

/// `cargo test --release --test shown more -- --ignored --nocapture`
#[test]
#[ignore = "takes minutes; run it by hand after changes"]
fn more() {
    for layers in [2, 4] {
        for copper_um in [35, 70] {
            for seed in 0..4 {
                wrong(layers, copper_um, seed).iter().for_each(|f| println!("     {f}"));
            }
        }
    }
}
