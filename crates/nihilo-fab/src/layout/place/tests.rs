//! The quick calculations of the search against slow ones.

use super::alike::Order;
use super::cost::Arrangement;
use super::model::{Freedom, Manner, Model, Pose};
use super::random::Random;
use super::search::{Plan, Search};
use super::{PLAN, Placer, placements};
use crate::layout::letters::letters;
use crate::layout::{crew::Crew, devices, legible};
use nihilo_geom::Shape;
use nihilo_geom::copper::Origin;
use nihilo_geom::place::{Clash, Footing, axis, clashes, fixed, misses, outline, rect};
use nihilo_geom::surface::{INK_GAP_MM, Mark, ink, openings};
use nihilo_ir::{Design, Face, Layout, PinRef, Placement, RectMm, SilkText};

#[path = "../../../tests/layout/measure.rs"]
#[allow(dead_code)]
mod measure;

fn device(name: &str) -> Design {
    devices::recipes().iter().find(|r| r.name == name).unwrap_or_else(|| panic!("no device {name}")).design()
}

fn some() -> Vec<Design> {
    let sockets = devices::two_sockets("size 42mm x 34mm; rules { mask-margin 0.05mm; edge 0.8mm }");
    // Something low, something turned that a plug would meet, and something on the other side.
    let below = devices::two_sockets(
        "size 46mm x 40mm; body \"cell\" 20mm x 14mm x 9mm at 20mm 24mm above 1mm; body \"weight\" 9mm x 7mm x 5mm at 36mm 9mm rot 30deg above 0.4mm; \
         body \"foam\" 16mm x 12mm x 3mm at 14mm 14mm below 0.8mm",
    );
    ["below", "fixed-mixture", "clock-case", "strip-8"].map(device).into_iter().chain([devices::sentinel(), sockets, below]).collect()
}

#[test]
fn steps_agree_with_a_fresh_calculation() {
    // With large currents from part to part, and letters on their way, which take no copper.
    let tab = |name: &str, pad: &str, hole: &str| {
        format!(
            "part {name} {{ class other\nbrief \"{name}\"\npin 1 A passive\npin 2 B passive\npin 3 C passive\nfootprint \"{name}\" {{\npad 1 {pad} 4mm x 4mm at 0mm 1.5mm {hole}\npad 2 rect 0.7mm x 0.9mm at -1.5mm -2.5mm\npad 3 rect 2.5mm x 0.9mm at 1mm -2.5mm\n}}\nbody 5mm x 6mm x 1mm leads 3mm color \"#202020\" }}\n"
        )
    };
    let parts = tab("Flat", "rect", "") + &tab("Pierced", "tht circle", "drill 2mm");
    let stage = devices::design_of(&format!(
        "use passive\n{parts}device Stage {{\nnet GND ground\nnet X 24V amps 8A\nnet Y amps 5A\nnet Z amps 8A\n\
         a: Flat\nb: Flat\nc: Pierced\ne: Pierced\nX -- a.A\nX -- b.C\nX -- c.A\nY -- a.C\nY -- c.C\nY -- e.C\nZ -- b.A\nZ -- e.A\n\
         a.B -- r: Res(1k) -- GND\nb.B -- r2: Res(1k) -- GND\nc.B -- GND\ne.B -- GND\n\
         board {{ size 40mm x 30mm\ntext \"BETWEEN\" at 20mm 15mm\ntext \"SOMEWHERE\" near b }}\n}}"
    ));
    assert_eq!(Model::new(&stage).lanes.len(), 3);
    for d in some().into_iter().chain([stage]) {
        let usual = Model::new(&d);
        for manner in [Manner::Usual, Manner::Spread, Manner::Askew] {
            let m = usual.in_manner(manner);
            let mut s = Search::new(&m, Random::new(3));
            for _ in 0..5 {
                s.anneal(&Plan { stages: 3, steps: 20, hot: 30.0, cold: 5.0, strict: (1.0, 5.0), raster: 4.0 });
                let (quick, slow) = (s.now.total(), Arrangement::new(&m, s.now.poses.clone()).total());
                assert!((quick.hard - slow.hard).abs() < 1e-9 && (quick.soft - slow.soft).abs() < 1e-6, "{quick:?} {slow:?}");
            }
        }
    }
}

#[test]
fn corners_for_the_jig_agree_with_a_second_count() {
    let mut seen = [0; 4];
    for name in ["below", "bare", "thermometer-crowded"] {
        let d = device(name);
        let m = Model::new(&d);
        for seed in 0..12 {
            let placed = placements(&Search::new(&m, Random::new(seed)).now);
            let missing = m.board.supports.missing(&d, &placed);
            assert_eq!(missing, 3usize.saturating_sub(measure::held_corners(&d, &placed)), "{name} {seed}");
            seen[missing] += 1;
        }
    }
    assert!(seen[0] > 5 && seen[1] + seen[2] > 5, "{seen:?}");
    // Screws hold it, or nothing can.
    let missing = |d: &Design| Model::new(d).board.supports.missing(d, &[]);
    assert_eq!(missing(&device("clock")), 0);
    let r = devices::Recipe { board: "place sw0 at 4mm 4mm\n place sw1 at 4mm 20mm", buttons: 2, ..Default::default() };
    let d = devices::design_of(&r.source((30.0, 24.0)));
    assert!(Model::new(&d).board.supports.is_empty() && measure::held_corners(&d, &[]) == 4);
}

/// Whether the dot beside pin 1 of the first cannot be printed whole because of
/// the second, or because of the edge of the board.
fn dot_is_cut(d: &Design, p: &Placement, q: Option<&Placement>) -> bool {
    let alone = |p: &Placement| Layout { placements: vec![*p], ..Layout::default() };
    let Some(dot) = ink(d, &alone(p), p.face).into_iter().find(|i| matches!(i.mark, Mark::Pin1(_))) else { return false };
    let near = |s: &Shape| dot.shape().distance(s) < INK_GAP_MM - 1e-6;
    let Some(q) = q else {
        let rim = outline(&d.board, dot.width_mm / 2.0 + INK_GAP_MM - 1e-6);
        return rim.distance_to(dot.from) > 0.0 || d.board.holes.iter().any(|h| near(&Shape::disc((h.x_mm, h.y_mm), h.keepout_mm)));
    };
    openings(d, &alone(q), p.face).iter().any(|o| matches!(o.origin, Origin::Pad(..)) && near(&o.shape))
}

#[test]
fn clashes_agree_with_the_rules() {
    let (mut free, mut clashing) = (0, 0);
    for d in some() {
        let m = Model::new(&d);
        for seed in 0..40 {
            let a = Search::new(&m, Random::new(seed)).now;
            let footings: Vec<Footing> = placements(&a).iter().map(|p| Footing::new(&d, p)).collect();
            for (i, f) in footings.iter().enumerate() {
                let odd = |f: &Footing| f.at.rot_deg % 90.0 != 0.0;
                let mut agree = |hard: f64, slow: bool, odd: bool, other: Option<&Footing>| {
                    // Slices may cover a little more than there is, never less.
                    assert!((hard > 0.0) == slow || (odd && hard > 0.0), "{hard} {slow} {:?} {:?}", f.at, other.map(|o| o.at));
                    *if slow { &mut clashing } else { &mut free } += 1;
                };
                if !m.items[i].is_fixed() {
                    agree(a.between(i, i).hard, f.clash_with_board(&d).is_some() || dot_is_cut(&d, &f.at, None), odd(f), None);
                }
                for (j, g) in footings.iter().enumerate().take(i) {
                    if !m.items[i].is_fixed() || !m.items[j].is_fixed() {
                        let cut = dot_is_cut(&d, &f.at, Some(&g.at)) || dot_is_cut(&d, &g.at, Some(&f.at));
                        agree(a.between(i, j).hard, f.clash(g).is_some() || cut, odd(f) || odd(g), Some(g));
                    }
                }
            }
        }
    }
    assert!(free > 1000 && clashing > 1000, "{free} {clashing}");
}

#[test]
fn wishes_agree_with_the_rules() {
    for d in some() {
        let m = Model::new(&d);
        for seed in 0..20 {
            let a = Search::new(&m, Random::new(seed)).now;
            let quick: f64 = (0..m.ties.len()).map(|t| a.tie(t).hard).sum();
            let l = Layout { placements: placements(&a), ..Layout::default() };
            let slow: f64 = misses(&d, &l).iter().map(|x| x.2).sum();
            let odd = m.items.iter().any(|i| matches!(i.freedom, Freedom::Fixed)) && l.placements.iter().any(|p| p.rot_deg % 90.0 != 0.0);
            assert!((quick - slow).abs() < if odd { 2.0 } else { 0.01 }, "{quick} {slow}");
        }
    }
}

/// Where the search would have the name of a pin, nobody takes it for that of
/// another pin of the part.
#[test]
fn names_of_pins_are_beside_their_pins() {
    let r = devices::Recipe { lights: 1, links: 1, outputs: 1, ..Default::default() };
    let named = ["rl0.A", "rl0.B", "dl0.A", "q0.G", "q0.D", "link0.P1", "link0.P3", "link0.P4"];
    for name in named {
        let board: &str = format!("text \"N2\" near {name}").leak();
        let d = devices::design_of(&devices::Recipe { board, ..r.clone() }.source((40.0, 30.0)));
        let (path, pin) = name.split_once('.').unwrap();
        let part = d.part_by_path(path).unwrap();
        let pin = d.def(part).pins.iter().position(|p| p.name == pin).unwrap();
        let m = Model::of(&d, &[part]);
        let ways = m.items[1].stances.iter().enumerate().filter(|(_, s)| s.cost < 10.0);
        let mut good = [0; 4];
        for (k, s) in ways {
            let (turn, b) = (k % 4, s.ink[0]);
            let at = Placement { part, x_mm: 0.0, y_mm: 0.0, rot_deg: 90.0 * turn as f64, face: Face::Top };
            let (x_mm, y_mm, rot_deg) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0, if b.width() < b.height() { 90.0 } else { 0.0 });
            let text = SilkText { text: "N2".into(), face: Face::Top, x_mm, y_mm, rot_deg };
            let l = Layout { placements: vec![at], ..Layout::default() };
            assert!(!legible::misnames(&d, &l, &text, PinRef { part, pin }), "{name} {at:?} {text:?}");
            good[turn] += 1;
        }
        assert!(good.iter().all(|n| *n > 0), "{name} {good:?}");
    }
}

/// A header at the edge, and a resistor somewhere on its other side.
#[test]
fn room_for_the_names_of_pins_agrees_with_the_letters() {
    const NAMES: [&str; 4] = ["GND", "TX", "RX", "3V3"];
    let texts = [0, 1, 2, 3].map(|i| format!("text \"{}\" near link0.P{}\n", NAMES[i], i + 1)).concat();
    let board = format!("place link0 edge right at 15mm\n {texts}");
    let d = devices::design_of(&devices::Recipe { links: 1, lights: 1, board: board.leak(), ..Default::default() }.source((40.0, 30.0)));
    let [header, resistor] = ["link0", "rl0"].map(|path| d.part_by_path(path).unwrap());
    let m = Model::of(&d, &[header, resistor]);
    let names = *m.letters_of[0].iter().find(|i| m.items[**i].stances[0].ink.len() == NAMES.len()).unwrap();
    let mut r = Random::new(6);
    let (mut roomy, mut unseen) = (0, 0);
    for _ in 0..250 {
        let (x, y, turn) = (29.0 + 8.0 * r.share(), 9.0 + 12.0 * r.share(), r.below(4));
        let beside = Placement { part: resistor, x_mm: x, y_mm: y, rot_deg: 90.0 * turn as f64, face: Face::Top };
        let mut l = Layout { placements: vec![fixed(&d, header).unwrap(), beside], ..Layout::default() };
        if !clashes(&d, &l.placements).is_empty() {
            continue;
        }
        let mut poses = vec![m.items[0].home; m.items.len()];
        poses[1] = Pose { x, y, turn };
        let room = (0..m.items[names].stances.len()).step_by(4).any(|way| {
            poses[names].turn = way;
            let a = Arrangement::new(&m, poses.clone());
            let own = m.items[names].stances[way].cost;
            own < 10.0 && a.between(names, names).soft == own && a.between(names, 1).soft == 0.0
        });
        l.texts = letters(&d, &l).texts;
        let in_line = legible::in_line(&d, &l, &NAMES);
        assert!(in_line || !room, "{:?} {:?}", l.placements, l.texts);
        roomy += usize::from(room);
        unseen += usize::from(in_line && !room);
    }
    assert!(roomy > 50 && unseen < roomy / 4, "{roomy} {unseen}");
}

/// The pads of two lights can come as close as 2 mm, where the lights stand exactly in
/// line and touch. Whoever is told that a wish is impossible will give it up.
#[test]
fn no_wish_is_blamed_that_can_be_kept() {
    let blamed = |board: &'static str| {
        let r = devices::Recipe { board, chain: 11, sensors: 1, lights: 3, links: 1, ..Default::default() };
        let d = devices::design_of(&r.source((62.5, 16.0)));
        let trouble = ["px5", "px0", "link0", "px3"].map(|p| (d.part_by_path(p).unwrap(), None, Clash::Outline));
        super::fit::torn(&d, &trouble).map(|e| e.message)
    };
    assert_eq!(blamed("place px5 near px10.DIN within 2.08mm"), None);
    let impossible = "no place keeps the wish `place px5 near px10.DIN within 1.9mm`";
    assert_eq!(blamed("place px5 near px10.DIN within 1.9mm").as_deref(), Some(impossible));
}

/// The parts of every repeated circuit by their names, unit by unit.
fn repeated(d: &Design) -> Vec<(Order, Vec<Vec<String>>)> {
    let m = Model::new(d);
    let name = |i: &usize| d.parts[m.items[*i].part.unwrap()].path.clone();
    m.alike.iter().map(|a| (a.order, a.units.iter().map(|u| u.iter().map(name).collect()).collect())).collect()
}

#[test]
fn repeated_circuits_are_found() {
    let all = repeated(&device("strip-8"));
    let [(Order::Chain, units)] = &all[..] else { panic!("{all:?}") };
    for (k, u) in units.iter().enumerate() {
        assert!(units.len() == 8 && u[..] == [format!("px{k}"), format!("px{k}.c_vdd")], "{units:?}");
    }
    // Every switched output is a header, a diode, a transistor and two resistors.
    let all = repeated(&device("loads"));
    let [(Order::Reading, units)] = &all[..] else { panic!("{all:?}") };
    for u in units {
        let number = u[0].strip_prefix("load").expect("the header is the largest");
        let mut own: Vec<&str> = u.iter().map(|p| p.strip_suffix(number).expect("one unit has one number")).collect();
        own.sort_unstable();
        assert_eq!(own, ["df", "load", "q", "rg", "rp"]);
    }
    let mut kinds: Vec<(usize, usize)> = repeated(&device("panel")).iter().map(|(_, u)| (u.len(), u[0].len())).collect();
    kinds.sort_unstable();
    assert_eq!(kinds, [(6, 1), (6, 2)], "six buttons, and six lamps with their resistors");
    assert!(repeated(&device("logger")).iter().all(|(order, _)| *order == Order::Any), "nobody counts voltage dividers");
    assert_eq!(repeated(&devices::sentinel()), []);
}

#[test]
fn arrays_stay_regular() {
    let d = device("strip-8");
    let m = Model::new(&d);
    let mut s = Search::new(&m, Random::new(1));
    s.anneal(&Plan { stages: 20, steps: 20, hot: 25.0, cold: 5.0, strict: (1.0, 50.0), raster: 4.0 });
    let units = &m.alike[0].units;
    let from = |i: usize, j: usize| {
        let (p, q) = (s.now.poses[i], s.now.poses[j]);
        let (x, y) = (q.x - p.x, q.y - p.y);
        // As seen from the first one.
        let (x, y) = [(x, y), (y, -x), (-x, -y), (-y, x)][p.turn];
        (x, y, (q.turn + 4 - p.turn) % 4)
    };
    let wanted = from(units[0][0], units[0][1]);
    for u in units {
        let (x, y, turn) = from(u[0], u[1]);
        assert!((x - wanted.0).abs() < 1e-9 && (y - wanted.1).abs() < 1e-9 && turn == wanted.2);
    }
}

#[test]
fn buttons_are_in_the_order_of_reading() {
    let d = device("panel");
    let m = Model::new(&d);
    let buttons = &m.alike.iter().find(|a| a.units[0].len() == 1).unwrap().units;
    let mut shapes = std::collections::BTreeSet::new();
    for seed in 0..60 {
        let s = Search::new(&m, Random::new(seed));
        let mut at: Vec<(i64, i64, usize)> = buttons
            .iter()
            .enumerate()
            .map(|(k, u)| {
                let p = s.now.poses[u[0]];
                ((-p.y * 1000.0).round() as i64, (p.x * 1000.0).round() as i64, k)
            })
            .collect();
        at.sort_unstable();
        assert!(at.iter().enumerate().all(|(k, a)| a.2 == k), "{at:?}");
        shapes.insert(at.iter().filter(|a| a.0 == at[0].0).count());
    }
    assert!(shapes.len() > 2, "different numbers of buttons in the first row: {shapes:?}");
}

/// How much a search that takes twenty times as long finds that this one does
/// not. Run it with `cargo test --release -p nihilo-fab --lib slow_search --
/// --ignored --nocapture`; `ONLY=name,name` chooses devices.
#[test]
#[ignore = "takes minutes"]
fn against_a_slow_search() {
    let only = std::env::var("ONLY").ok();
    let wanted = |n: &str| only.as_deref().is_none_or(|o| o.split(',').any(|x| x == n));
    let mut all = vec![("sentinel", devices::sentinel()), ("guide", devices::guide()), ("blank", devices::blank())];
    all.extend(devices::recipes().iter().map(|r| (r.name, r.design())));
    all.retain(|x| wanted(x.0));
    let (mut sum, mut count) = (0.0, 0);
    println!("device                quick  wire   loop   slow  wire   loop   wire more");
    for (name, d) in &all {
        let placer = Placer::new(d).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let best = |plan: &Plan| {
            let one = |k: usize| placer.follow(plan, Search::new(&placer.m, Random::new(k as u64)), k as u64);
            let legal = Crew::quiet(4).all("", 4, one).into_iter().filter(|f| f.clashes == 0 && f.missed == 0);
            legal.min_by(|a, b| a.untidy.cmp(&b.untidy).then(a.cost.total_cmp(&b.cost))).expect("one attempt succeeds")
        };
        let quick = best(&PLAN);
        let slow = best(&Plan { steps: 20 * PLAN.steps, ..PLAN });
        let wire = |f: &super::Found| measure::wire_length(d, &f.placements);
        let worst = |f: &super::Found| measure::loops(d, &f.placements).iter().map(|x| x.1).fold(0.0, f64::max);
        let more = wire(&quick) / wire(&slow) - 1.0;
        println!(
            "{name:20} {:6.1} {:6.1} {:5.2} {:6.1} {:6.1} {:5.2} {:6.1}%",
            quick.cost,
            wire(&quick),
            worst(&quick),
            slow.cost,
            wire(&slow),
            worst(&slow),
            100.0 * more
        );
        sum += more;
        count += 1;
    }
    println!("on average {:.1}% more wire", 100.0 * sum / f64::from(count));
}

/// A chip without leads, 32 pins 0.5 mm apart around a pad for the heat, a resistor at each
/// signal, on four layers.
fn leadless() -> Design {
    let (mut pads, mut pins, mut wires) = (String::new(), String::new(), String::new());
    for i in 0..32 {
        let along = 0.5 * ((i % 8) as f64 - 3.5);
        let (x, y) = [(-2.45, -along), (along, -2.45), (2.45, along), (-along, 2.45)][i / 8];
        let (w, h) = if i / 8 % 2 == 0 { (0.8, 0.3) } else { (0.3, 0.8) };
        pads += &format!("pad {} rect {w}mm x {h}mm at {x}mm {y}mm\n", i + 1);
        if i % 8 == 7 {
            pins += &format!("pin {} V{i} power-in operating 1.8V..3.6V\n", i + 1);
            wires += &format!("u.V{i} -- V3\nV3 -- c{i}: Cap(100nF) {{ near u.V{i} within 4mm }} -- GND\n");
        } else {
            pins += &format!("pin {} P{i} passive\n", i + 1);
            let to = if i % 2 == 0 { "GND".into() } else { format!("h{}.P{}", i / 8, i % 8 / 2 + 1) };
            wires += &format!("u.P{i} -- r{i}: Res(1k) -- {to}\n");
        }
    }
    let headers: String = (0..4).map(|i| format!("h{i}: Header4\nh{i}.P4 -- V3\n")).collect();
    let mut d = devices::design_of(&format!(
        "use passive, connector/header
        part Chip {{
            class other
            brief \"a chip\"
            {pins} pin 33 EP ground
            footprint \"QFN-32\" {{ {pads} pad 33 rect 3.45mm x 3.45mm at 0mm 0mm }}
            body 5mm x 5mm x 0.9mm color \"#202020\"
        }}
        device Dense {{
            net V3 3.3V
            net GND ground
            u: Chip
            u.EP -- GND
            pw: Header4
            pw.P1 -- V3
            pw.P2 -- GND
            {headers}{wires}
            board {{
                size 34mm x 34mm; test-points none
                rules {{ track 0.15mm; clearance 0.15mm; power-track 0.3mm; via 0.45mm drill 0.2mm }}
            }}
        }}"
    ));
    d.board.layers = 4;
    d
}

/// A track leaves such a pin outwards and needs a via there, 0.45 mm with 0.15 mm on both sides.
/// Only the capacitors of its supplies may stand closer.
#[test]
fn pins_without_leads_have_room_for_vias() {
    let d = leadless();
    let u = d.part_by_path("u").unwrap();
    let mut mm = Vec::new();
    let placer = Placer::new(&d).unwrap_or_else(|e| panic!("{}", e.0[0].message));
    for seed in 1..=8 {
        let found = placer.search(seed);
        assert_eq!(found.clashes, 0);
        let pads = |p: &Placement| {
            p.pads(d.footprint(p.part))
                .map(|x| x.0)
                .map(|x| rect(p, &RectMm { x0: x.x - x.w / 2.0, y0: x.y - x.h / 2.0, x1: x.x + x.w / 2.0, y1: x.y + x.h / 2.0 }))
                .collect::<Vec<_>>()
        };
        let chip = pads(found.placements.iter().find(|p| p.part == u).unwrap());
        for p in found.placements.iter().filter(|p| p.part != u && !d.parts[p.part].path.starts_with('c')) {
            let gap = pads(p).iter().flat_map(|a| chip.iter().map(move |b| a.distance(b))).fold(f64::INFINITY, f64::min);
            mm.push((gap * 100.0).round() / 100.0);
        }
    }
    mm.sort_by(f64::total_cmp);
    assert!(mm[0] >= 0.75, "{:?}", &mm[..12]);
}

/// The magnet turns on the axis of the motor, which is the middle of its round board.
#[test]
fn an_encoder_stands_on_the_axis() {
    let device = |board: &str, more: &str| {
        devices::design_of(&format!(
            "use encoder/magnetic, connector/header, passive
            device Joint {{
                net V3 3.3V; net GND ground
                pw: Header4; pw.P1 -- V3; pw.P2 -- GND
                enc: Mt6701(1000); enc.VDD -- V3; enc.GND -- GND
                {more}
                V3 -- c0: Cap(100nF) -- GND
                V3 -- r0: Res(1k) -- r1: Res(1k) -- GND
                board {{ {board}; test-points none }}
            }}"
        ))
    };
    let stands = |d: &Design| {
        let found = Placer::new(d).unwrap_or_else(|e| panic!("{}", e.0[0].message)).search(1);
        assert_eq!((found.clashes, found.missed), (0, 0));
        let p = found.placements[d.part_by_path("enc").unwrap()];
        assert_eq!(p.part, d.part_by_path("enc").unwrap());
        (p.x_mm, p.y_mm, p.face)
    };
    assert_eq!(stands(&device("circle 33.3mm", "")), (16.65, 16.65, Face::Top));
    assert_eq!(stands(&device("circle 33.3mm; place enc bottom", "")), (16.65, 16.65, Face::Bottom));
    // The source knows better, the shaft goes through the board, or nobody knows which is meant.
    let second = "two: Mt6701(1000); two.VDD -- V3; two.GND -- GND";
    assert_eq!(stands(&device("circle 33.3mm; place enc at 10mm 12mm", "")), (10.0, 12.0, Face::Top));
    for (board, more) in [("circle 40mm; cutout circle 12mm", ""), ("circle 33.3mm", second), ("size 33.3mm x 33.3mm", "")] {
        assert_eq!(axis(&device(board, more)), None, "{board} {more}");
    }
}

/// Letters lie on the solder mask and take no copper from a large current, and a part that is wired
/// to the board has none on it.
#[test]
fn letters_and_wired_parts_beside_a_large_current() {
    let d = devices::design_of(
        "use connector/screw-terminal
        part Stop {
            class switch
            brief \"an emergency stop on two wires\"
            off-board
            pin 1 A passive
            pin 2 B passive
            source { maker \"Works\"; mpn \"STOP\"; supplier \"Switch shop\"; price 1USD; as-of \"2026-12-24\" }
        }
        device Strip {
            net VIN 12V amps 5A
            net GND ground
            in: Screw2; out: Screw2; stop: Stop
            in.P1 -- VIN; in.P2 -- GND; out.P1 -- VIN; out.P2 -- GND; stop.A -- VIN; stop.B -- GND
            board { size 40mm x 30mm; place in edge left; place out edge right; text \"12V 5A\" at 20mm 15mm }
        }",
    );
    let l = crate::layout::layout(&d, &crate::LayoutOptions { seed: 1, effort: 1 }).unwrap_or_else(|e| panic!("{}", e.0[0].message));
    assert!(l.placements.len() == 2 && l.unrouted.is_empty(), "{:?}", l.unrouted);
}

/// The source allows 10 mm and the part 3: the refusal says who wants the smaller number, which stands nowhere in the source.
#[test]
fn a_refusal_names_who_wants_it_that_near() {
    let d = |within: &str| {
        devices::design_of(&format!(
            "use passive, sensor/sht40
            device Far {{
                net V3 3.3V
                net GND ground
                t: Sht40
                t.VDD -- V3
                t.VSS -- GND
                V3 -- c: Cap(100nF) {{ near t.VDD within {within} }} -- GND
                board {{ size 30mm x 20mm; place t at 8mm 10mm; place c at 16mm 10mm }}
            }}"
        ))
    };
    let said = |within: &str| {
        let e = crate::layout::layout(&d(within), &crate::LayoutOptions::default()).unwrap_err();
        e.0.iter().map(|e| e.message.clone()).collect::<Vec<_>>().join("\n")
    };
    let asked = said("10mm");
    assert!(asked.contains("near t.VDD within 3mm`, which Sht40 asks for,"), "{asked}");
    let own = said("2mm");
    assert!(own.contains("within 2mm` by") && !own.contains("asks for"), "{own}");
}
