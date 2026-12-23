//! Devices and placements to try the router on. The placer has its own tests;
//! here a plain search is enough, and it can be asked for things no sensible
//! placer does.

use nihilo_geom::place::{self, Footing};
use nihilo_ir::*;
use nihilo_lang::{Project, compile};
use std::fmt::Write;
use std::path::Path;

/// SplitMix64.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn within(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn chance(&mut self, p: f64) -> bool {
        self.within(0.0, 1.0) < p
    }
}

pub fn sentinel() -> Design {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel");
    let c = compile(&Project::load(&dir).unwrap_or_else(|e| panic!("{e:?}")));
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

pub fn device(source: &str) -> Design {
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}\n{source}", c.diags.render(&c.sources)))
}

/// Angles the search may turn parts to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turns {
    Quarter,
    Eighth,
    Any,
}

/// Simulated annealing: no clashes, wishes kept, short connections. `None` when
/// it finds no place for everything.
pub fn placed(d: &Design, seed: u64, turns: Turns, moves: usize) -> Option<Vec<Placement>> {
    let mut rng = Random(seed ^ 0x51ed);
    let ids: Vec<PartId> = d.real_parts().map(|(id, _)| id).collect();
    let (w, h) = (d.board.width_mm, d.board.height_mm);
    let edge = |id: PartId| {
        d.parts[id].hints.iter().find_map(|x| match x {
            PlacementHint::Edge { side, .. } => Some(*side),
            _ => None,
        })
    };
    let angle = |rng: &mut Random| match turns {
        Turns::Quarter => 90.0 * rng.below(4) as f64,
        Turns::Eighth => 45.0 * rng.below(8) as f64,
        Turns::Any => (rng.within(0.0, 360.0)).round(),
    };
    let fixed: Vec<bool> = ids.iter().map(|id| place::fixed(d, *id).is_some()).collect();
    let mut at: Vec<Placement> = ids
        .iter()
        .map(|&part| {
            place::fixed(d, part).unwrap_or_else(|| match edge(part) {
                Some(side) => {
                    let along = if matches!(side, Side::Left | Side::Right) { h } else { w };
                    place::at_edge(d, part, side, rng.within(0.1 * along, 0.9 * along))
                }
                None => Placement {
                    part,
                    x_mm: rng.within(2.0, w - 2.0),
                    y_mm: rng.within(2.0, h - 2.0),
                    rot_deg: 90.0 * rng.below(4) as f64,
                    layer: place::layer(d, part),
                },
            })
        })
        .collect();
    let mut feet: Vec<Footing> = at.iter().map(|p| Footing::new(d, p)).collect();
    let nets = wires(d, &ids);
    let mine: Vec<Vec<usize>> = (0..ids.len()).map(|i| (0..nets.len()).filter(|n| nets[*n].iter().any(|p| p.0 == i)).collect()).collect();
    let index = |part: PartId| ids.binary_search(&part).ok();
    let linked: Vec<Vec<usize>> = (0..ids.len())
        .map(|i| {
            let about =
                |h: &PlacementHint| matches!(h, PlacementHint::Near { part, .. } | PlacementHint::Away { part, .. } if *part == ids[i]);
            (0..ids.len()).filter(|j| d.parts[ids[*j]].hints.iter().any(about)).collect()
        })
        .collect();

    let length = |at: &[Placement], net: usize| -> f64 {
        let points = nets[net].iter().map(|(i, x, y)| at[*i].apply((*x, *y)));
        let (mut a, mut b) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        for p in points {
            a = (a.0.min(p.0), a.1.min(p.1));
            b = (b.0.max(p.0), b.1.max(p.1));
        }
        b.0 - a.0 + b.1 - a.1
    };
    let wishes = |at: &[Placement], i: usize| -> f64 {
        let other = |part| index(part).map(|j| at[j]);
        d.parts[ids[i]].hints.iter().map(|h| place::miss(d, &at[i], h, other)).map(|m| if m > 0.001 { 1.0 + m } else { 0.0 }).sum()
    };
    let crowd = |feet: &[Footing], i: usize| -> f64 {
        let mut sum = if feet[i].clash_with_board(d).is_some() { 6.0 } else { 0.0 };
        for (j, f) in feet.iter().enumerate() {
            if j != i && feet[i].clash(f).is_some() {
                let (a, b) = (feet[i].room(), f.room());
                let depth = (a.max.0.min(b.max.0) - a.min.0.max(b.min.0)).min(a.max.1.min(b.max.1) - a.min.1.max(b.min.1));
                sum += 4.0 + depth.min(4.0);
            }
        }
        sum
    };
    let cost = |at: &[Placement], feet: &[Footing], i: usize| -> f64 {
        let wire: f64 = mine[i].iter().map(|n| length(at, *n)).sum();
        let wish: f64 = wishes(at, i) + linked[i].iter().map(|j| wishes(at, *j)).sum::<f64>();
        0.15 * wire + 6.0 * wish + 5.0 * crowd(feet, i)
    };
    let free: Vec<usize> = (0..ids.len()).filter(|i| !fixed[*i]).collect();
    if !free.is_empty() {
        for step in 0..moves {
            let heat = 1.0 - step as f64 / moves as f64;
            let temperature = 0.02 + 12.0 * heat.powi(3);
            let i = free[rng.below(free.len())];
            let (old, old_foot) = (at[i], feet[i].clone());
            let before = cost(&at, &feet, i);
            let kind = rng.within(0.0, 1.0);
            if let Some(side) = edge(ids[i]) {
                let along = if matches!(side, Side::Left | Side::Right) { h } else { w };
                at[i] = place::at_edge(d, ids[i], side, rng.within(1.0, along - 1.0));
            } else if kind < 0.7 {
                let reach = 0.1 + 8.0 * heat * heat;
                at[i].x_mm = snap(old.x_mm + rng.within(-reach, reach), turns).clamp(0.5, w - 0.5);
                at[i].y_mm = snap(old.y_mm + rng.within(-reach, reach), turns).clamp(0.5, h - 0.5);
            } else if kind < 0.85 {
                at[i].rot_deg = angle(&mut rng);
            } else {
                at[i].x_mm = snap(rng.within(1.0, w - 1.0), turns);
                at[i].y_mm = snap(rng.within(1.0, h - 1.0), turns);
            }
            feet[i] = Footing::new(d, &at[i]);
            let worse = cost(&at, &feet, i) - before;
            if worse > 0.0 && !rng.chance((-worse / temperature).exp()) {
                (at[i], feet[i]) = (old, old_foot);
            }
        }
    }
    place::clashes(d, &at).is_empty().then_some(at)
}

/// People put parts on a raster of 0.05 mm unless they turn them freely.
fn snap(x: f64, turns: Turns) -> f64 {
    if turns == Turns::Any { x } else { (x * 20.0).round() / 20.0 }
}

/// Pads of every net but the ground: number of the part among `ids`, place in
/// the footprint.
fn wires(d: &Design, ids: &[PartId]) -> Vec<Vec<(usize, f64, f64)>> {
    let mut nets = vec![Vec::new(); d.nets.len()];
    for (i, &part) in ids.iter().enumerate() {
        for pad in &d.footprint(part).pads {
            if let Some(net) = d.pad_net(part, pad).filter(|n| *n != d.ground) {
                nets[net].push((i, pad.x, pad.y));
            }
        }
    }
    nets.retain(|n| n.len() > 1);
    nets
}

/// Share of the board that courtyards cover, on the fuller side.
pub fn crowding(d: &Design) -> f64 {
    let mut needed = [0.0; 2];
    for (id, _) in d.real_parts() {
        let c = &d.footprint(id).courtyard;
        needed[place::layer(d, id).index()] += c.width() * c.height();
    }
    let holes: f64 = d.board.holes.iter().map(|h| h.keepout_mm.powi(2) * std::f64::consts::FRAC_PI_4).sum();
    needed[0].max(needed[1]) / (d.board.width_mm * d.board.height_mm - holes)
}

/// What a generated board should be like.
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    pub seed: u64,
    /// Share of the board covered by courtyards.
    pub fill: f64,
    /// Longer side over shorter side.
    pub aspect: f64,
    /// Share of the small parts on the solder side.
    pub below: f64,
    pub turns: Turns,
}

/// A microcontroller with a random choice of what the registry offers around it.
pub fn generated(w: &Wanted) -> Design {
    let mut rng = Random(w.seed);
    let r = &mut rng;
    let (mut s, mut hints) = (String::new(), String::new());
    let usb = r.chance(0.6);
    let _ = writeln!(s, "net V3 3.3V\nnet GND ground\nmcu: Ch32v003\nmcu.VDD -- V3\nmcu.VSS -- GND");
    let mut small: Vec<String> = Vec::new();
    if usb {
        let _ = writeln!(s, "net V5 5V\nusb: UsbPower\nusb.vbus -- V5\nusb.v3v3 -- V3\nusb.gnd -- GND");
        let _ = writeln!(hints, "place usb.j edge bottom");
    } else {
        let _ = writeln!(s, "net V5 5V\npw: Header4\npw.P1 -- V5\npw.P2 -- GND\npw.P4 -- GND");
        let _ = writeln!(hints, "place pw edge left");
        let _ = writeln!(s, "ldo: Ap2112k33\nldo.VIN -- V5\nldo.EN -- V5\nldo.GND -- GND\nldo.VOUT -- V3");
        let _ = writeln!(
            s,
            "V5 -- cin: Cap(4.7uF, volts: 25V) {{ near ldo.VIN }} -- GND\nV3 -- cout: Cap(10uF, volts: 25V) {{ near ldo.VOUT }} -- GND"
        );
        small.extend(["cin".into(), "cout".into()]);
    }
    let mut pins = 16;
    if r.chance(0.6) {
        let _ = writeln!(s, "env: Sht40\nenv.VDD -- V3\nenv.VSS -- GND\nmcu.i2c(bus) -- env.i2c");
        pins -= 2;
        if r.chance(0.5) {
            let _ = writeln!(s, "bh: Header4\nbh.P1 -- GND\nbh.P2 -- V3\nmcu.i2c(bus).sda -- bh.P3\nmcu.i2c(bus).scl -- bh.P4");
        }
    }
    if r.chance(0.7) {
        let _ = writeln!(s, "link: Header4\nlink.P1 -- GND\nlink.P4 -- V3");
        let _ = writeln!(hints, "place link edge right");
        let _ = writeln!(s, "mcu.uart(serial).tx -- rtx: Res(470) -- link.P2\nmcu.uart(serial).rx -- rrx: Res(470) -- link.P3");
        small.extend(["rtx".into(), "rrx".into()]);
        pins -= 2;
    }
    if r.chance(0.4) {
        let _ = writeln!(s, "bz: Buzzer\nbz.vcc -- V3\nbz.gnd -- GND\nmcu.pwm(tone) -- bz.drive");
        pins -= 1;
    }
    let lights = r.below(7).min(pins);
    for i in 0..lights {
        let _ = writeln!(s, "mcu.out(l{i}) -- rl{i}: Res(1k) -- dl{i}: Led(green) -- GND");
        small.push(format!("rl{i}"));
    }
    pins -= lights;
    let buttons = r.below(4).min(pins);
    for i in 0..buttons {
        let _ = writeln!(s, "mcu.in(k{i}) -- sw{i}: Button -- GND\nmcu.in(k{i}) -- ck{i}: Cap(100nF) -- GND");
        small.push(format!("ck{i}"));
    }
    pins -= buttons;
    if pins > 0 && r.chance(0.5) {
        let _ = writeln!(s, "V5 -- ra: Res(100k) -- mcu.adc(level) -- rb: Res(47k) -- GND\nmcu.adc(level) -- cl: Cap(100nF) -- GND");
        small.extend(["ra".into(), "rb".into(), "cl".into()]);
        pins -= 1;
    }
    let strip = r.below(6);
    if pins > 0 && strip > 0 {
        let _ = writeln!(s, "ls: LevelShift\nls.VCC -- V5\nls.GND -- GND\nmcu.out(data) -- ls.A");
        for i in 0..strip {
            let _ = writeln!(s, "px{i}: Ws2812b\npx{i}.VDD -- V5\npx{i}.VSS -- GND");
            let from = if i == 0 { "ls.Y".to_string() } else { format!("px{}.DOUT", i - 1) };
            let _ = writeln!(s, "{from} -- px{i}.DIN");
        }
        pins -= 1;
    }
    for i in 0..r.below(4).min(pins) {
        let _ = writeln!(s, "mcu.out(m{i}) -- rg{i}: Res(220) -- q{i}.G\nq{i}: Ao3400a\nq{i}.S -- GND\nV5 -- rd{i}: Res(1k) -- q{i}.D");
        small.extend([format!("rg{i}"), format!("rd{i}")]);
    }
    for name in &small {
        if r.chance(w.below) {
            let _ = writeln!(hints, "place {name} bottom");
        }
    }
    let board = |size: (f64, f64), screws: bool| {
        let screws = if screws { "screws \"M2.5\" inset 3.5mm" } else { "" };
        let uses = "use passive, mcu/ch32v003, power/usb-c-3v3, power/ap2112k, sensor/sht40, connector/header, led/indicator, led/ws2812b, switch/ts1187a, sounder/mlt8530, logic/level-shift, transistor/ao3400a";
        let board = format!("board {{ size {:.1}mm x {:.1}mm; corner 1mm; {screws}\n{hints} }}", size.0, size.1);
        format!("{uses}\ndevice T {{\n{s}\n{board}\n}}")
    };
    // The size follows from what the parts need.
    let trial = device(&board((100.0, 100.0), false));
    let screws = r.chance(0.4);
    let holes = if screws { 4.0 * 5.4f64.powi(2) * std::f64::consts::FRAC_PI_4 } else { 0.0 };
    let area = crowding(&trial) * 100.0 * 100.0 / w.fill + holes;
    let long = (area * w.aspect).sqrt();
    device(&board((long.max(16.0), (area / long).max(16.0)), screws && area / long > 14.0))
}

/// Parts with two or more pads whose wiring is drawn by lot: far more tangled
/// than a real circuit.
pub fn tangled(seed: u64, parts: usize, fill: f64) -> Design {
    let mut r = Random(seed);
    let mut s = String::from("net V 3.3V\nnet GND ground\n");
    let kinds = ["Res(1k)", "Cap(100nF)", "Header4", "Button", "Ao3400a", "Ap2112k33"];
    let pins: [&[&str]; 6] =
        [&["A", "B"], &["A", "B"], &["P1", "P2", "P3", "P4"], &["A", "B"], &["G", "S", "D"], &["VIN", "GND", "EN", "VOUT"]];
    let mut ends = Vec::new();
    for i in 0..parts {
        let k = if r.chance(0.7) { r.below(2) } else { r.below(kinds.len()) };
        let _ = writeln!(s, "p{i}: {}", kinds[k]);
        ends.extend(pins[k].iter().map(|pin| format!("p{i}.{pin}")));
    }
    for i in (1..ends.len()).rev() {
        ends.swap(i, r.below(i + 1));
    }
    let mut rest = &ends[..];
    let mut nets = Vec::new();
    while rest.len() > 1 {
        let n = (2 + r.below(3)).min(rest.len());
        nets.push(rest[..n].join(" -- "));
        rest = &rest[n..];
    }
    for (i, n) in nets.iter().enumerate() {
        let _ = match i % 6 {
            0 => writeln!(s, "GND -- {n}"),
            1 if i < 12 => writeln!(s, "V -- {n}"),
            _ => writeln!(s, "{n}"),
        };
    }
    let text = |side: f64| {
        let uses = "use passive, connector/header, switch/ts1187a, transistor/ao3400a, power/ap2112k";
        format!("{uses}\ndevice T {{\n{s}\nboard {{ size {side:.1}mm x {side:.1}mm; corner 1mm; test-points none }}\n}}")
    };
    let trial = device(&text(100.0));
    device(&text((crowding(&trial) * 1e4 / fill).sqrt()))
}
