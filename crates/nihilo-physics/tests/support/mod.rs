//! Boards for the tests.
#![allow(clippy::disallowed_methods)] // it calculates in another way than what it tests
#![allow(dead_code)]

use nihilo_geom::{Shape, copper, distance, grow, intersect, place, subtract, union};
use nihilo_ir::*;
use nihilo_lang::{Project, compile};

/// A single land of the given size, for a current or for heat.
pub fn lug(name: &str, width: f64, height: f64) -> String {
    format!(
        "part {name} {{ class connector; pin 1 P passive; footprint \"{name}\" {{ pad 1 rect {width}mm x {height}mm at 0mm 0mm }}
            body 1mm x 1mm x 1mm }}\n"
    )
}

pub fn design(source: &str) -> Design {
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

pub fn part(d: &Design, path: &str) -> PartId {
    d.part_by_path(path).unwrap_or_else(|| panic!("no part {path}"))
}

pub fn net(d: &Design, name: &str) -> NetId {
    d.net_by_name(name).unwrap_or_else(|| panic!("no net {name}"))
}

pub fn pin(d: &Design, path: &str) -> PinRef {
    let (part_path, name) = path.rsplit_once('.').expect("a pin is `part.PIN`");
    let part = part(d, part_path);
    PinRef { part, pin: d.def(part).pin(name).unwrap_or_else(|| panic!("no pin {path}")) }
}

/// Puts parts on the component side, by path, centre and angle.
pub fn put(d: &Design, l: &mut Layout, parts: &[(&str, f64, f64, f64)]) {
    for (path, x_mm, y_mm, rot_deg) in parts {
        l.placements.push(Placement { part: part(d, path), x_mm: *x_mm, y_mm: *y_mm, rot_deg: *rot_deg, face: Face::Top });
    }
    l.placements.sort_by_key(|p| p.part);
}

pub fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Polygon {
    vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)].into()
}

/// The sample as its makers would lay it out: places, tracks and vias of a
/// finished board, by name, so that it survives new parts.
pub fn sentinel() -> (Design, Layout) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");
    let c = compile(&Project::load(std::path::Path::new(dir)).expect("the sample is there"));
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let l = read_layout(&d, include_str!("sentinel.layout"));
    (d, l)
}

pub fn read_layout(d: &Design, text: &str) -> Layout {
    let mut l = Layout::default();
    let layer = |word: &str| if word == "top" { Face::Top } else { Face::Bottom };
    for line in text.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        let n = |i: usize| w[i].parse::<f64>().unwrap_or_else(|_| panic!("{line}"));
        match w[0] {
            "place" => {
                let at = Placement { part: part(d, w[1]), x_mm: n(2), y_mm: n(3), rot_deg: n(4), face: layer(w[5]) };
                l.placements.push(at);
            }
            "track" => {
                let (net, layer) = (net(d, w[1]), layer(w[2]));
                l.tracks.push(Track { net, layer: Copper(layer as u8), width_mm: n(3), from: (n(4), n(5)), to: (n(6), n(7)) });
            }
            "via" => l.vias.push(Via { net: net(d, w[1]), x_mm: n(2), y_mm: n(3), drill_mm: n(4), diameter_mm: n(5) }),
            other => panic!("{other}"),
        }
    }
    l.placements.sort_by_key(|p| p.part);
    pour(d, &mut l);
    l
}

/// Fills both sides with ground after the rule of docs/FAB.md.
pub fn pour(d: &Design, l: &mut Layout) {
    l.pours =
        Face::ALL.map(|layer| Pour { net: d.ground, layer: Copper(layer as u8), polygons: ground(d, l, layer) }).into_iter().collect();
}

fn ground(d: &Design, l: &Layout, layer: Face) -> Vec<Polygon> {
    const ERROR: f64 = 0.005;
    let r = &d.board.rules;
    let polygon = |s: Shape| Polygon::from(s.polygon(ERROR));
    let (own, foreign): (Vec<_>, Vec<_>) = copper::pieces(d, l, Copper(layer as u8)).into_iter().partition(|p| p.net == Some(d.ground));
    let through = |p: &&copper::Piece| matches!(p.origin, copper::Origin::Pad(part, i) if d.footprint(part).pads[i].kind == PadKind::Tht);
    let mut keep: Vec<Polygon> = foreign.iter().map(|p| polygon(p.shape.grown(r.clearance_mm))).collect();
    keep.extend(own.iter().filter(through).map(|p| polygon(p.shape.grown(r.clearance_mm))));
    let screws = copper::holes(d, l).into_iter().filter(|h| !h.plated);
    keep.extend(screws.map(|h| polygon(h.shape.grown(r.hole_clearance_mm))));
    keep.extend(d.board.holes.iter().map(|h| polygon(Shape::disc((h.x_mm, h.y_mm), h.keepout_mm))));
    let area = subtract(&[polygon(place::outline(&d.board, r.edge_mm))], &keep);
    let wide_enough = grow(&grow(&area, -r.track_mm / 2.0), r.track_mm / 2.0);
    let spokes: Vec<Polygon> = own
        .iter()
        .filter(through)
        .flat_map(|p| {
            let b = p.shape.bounds();
            let (x, y) = ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0);
            let (w, h) = ((b.max.0 - b.min.0) / 2.0 + 2.0 * r.clearance_mm, (b.max.1 - b.min.1) / 2.0 + 2.0 * r.clearance_mm);
            [((x - w, y), (x + w, y)), ((x, y - h), (x, y + h))].map(|(a, b)| polygon(Shape::stroke(a, b, r.power_track_mm)))
        })
        .collect();
    let foreign: Vec<Polygon> = foreign.iter().map(|p| polygon(p.shape.grown(r.clearance_mm))).collect();
    let all = union(&intersect(&area, &wide_enough), &subtract(&spokes, &foreign));
    // Islands that nothing connects are no use.
    let holds = |p: &Polygon| own.iter().any(|o| distance(std::slice::from_ref(p), &o.shape) == 0.0);
    all.into_iter().filter(holds).collect()
}

/// A run of one device in which nothing happens.
pub fn quiet_run(d: &Design, seconds: f64) -> SimReport {
    let node = NodeReport {
        parts: vec![PartStress::default(); d.parts.len()],
        nets: vec![NetStress::default(); d.nets.len()],
        ..NodeReport::default()
    };
    SimReport {
        scenario: "test".into(),
        fidelity: Fidelity::Exact,
        passed: true,
        seconds,
        host_seconds: 0.0,
        checks: Vec::new(),
        nodes: vec![node],
    }
}

/// A signal between two levels with edges of the given length, 30 to 70 %.
pub fn toggling(low: f64, high: f64, edges: u64, rise: f64, fall: f64) -> NetStress {
    NetStress {
        min_volts: low,
        max_volts: high,
        avg_volts: (low + high) / 2.0,
        final_volts: high,
        edges,
        rise_seconds: rise,
        fall_seconds: fall,
        lowest_high: Some(high),
        highest_low: Some(low),
        ..NetStress::default()
    }
}

/// What the sample does in five seconds: it reads its sensor, shows the values,
/// reports on the serial line, blinks, and sounds the alarm for one of them.
pub fn sentinel_run(d: &Design) -> SimReport {
    let mut run = quiet_run(d, 5.0);
    let node = &mut run.nodes[0];
    let nets = [
        ("BUS_SDA", toggling(0.09, 3.3, 120_000, 190e-9, 4e-9)),
        ("BUS_SCL", toggling(0.09, 3.3, 240_000, 170e-9, 4e-9)),
        ("SERIAL_TX", toggling(0.0, 3.3, 1_500, 0.6e-9, 0.5e-9)),
        ("SERIAL_RX", toggling(0.05, 3.3, 10, 6e-9, 6e-9)),
        ("link.P2", toggling(0.0, 3.3, 1_500, 5e-9, 5e-9)),
        ("link.P3", toggling(0.0, 3.3, 10, 1e-9, 1e-9)),
        ("BUTTON", toggling(0.0, 3.3, 8, 1.2e-6, 2e-9)),
        ("STATUS", toggling(0.0, 3.3, 10, 1e-9, 1e-9)),
        ("TONE", toggling(0.0, 3.3, 5_400, 4e-9, 4e-9)),
        ("buzzer.q.G", toggling(0.0, 3.27, 5_400, 90e-9, 90e-9)),
        // Without an input the runs count no edges.
        ("buzzer.bz.N", NetStress { max_volts: 4.1, ..NetStress::default() }),
        ("rled.B", NetStress { max_volts: 2.0, ..NetStress::default() }),
        ("VSENSE", NetStress { max_volts: 1.6, ..NetStress::default() }),
    ];
    for (name, stress) in nets {
        node.nets[net(d, name)] = stress;
    }
    let parts = [
        ("mcu", 4.5e-3, 15e-3, 14e-3),
        ("oled", 12e-3, 20e-3, 40e-3),
        ("env", 0.3e-3, 0.6e-3, 1e-3),
        ("usb.ldo", 24e-3, 90e-3, 41e-3),
        ("buzzer.bz", 7e-3, 85e-3, 7e-3),
        ("buzzer.q", 7e-3, 85e-3, 0.2e-3),
        ("buzzer.dfly", 3e-3, 80e-3, 3e-3),
        ("buzzer.rg", 0.0, 1e-3, 0.0),
        ("rled", 0.6e-3, 1.2e-3, 0.7e-3),
        ("dled", 0.6e-3, 1.2e-3, 1.3e-3),
        ("rtx", 0.0, 0.2e-3, 0.0),
        ("rtop", 34e-6, 34e-6, 0.1e-3),
        ("rbot", 34e-6, 34e-6, 0.05e-3),
    ];
    for (path, avg_amps, peak_amps, avg_watts) in parts {
        node.parts[part(d, path)] = PartStress { avg_amps, peak_amps, avg_watts, ..PartStress::default() };
    }
    run
}

/// Heat per part of the sample while everything runs at once, as the simulator
/// adds it up.
pub fn sentinel_watts(d: &Design) -> Vec<f64> {
    sentinel_run(d).nodes[0].parts.iter().map(|p| p.avg_watts).collect()
}

/// Currents of the supply pins of the sample: everything enters by the USB socket
/// and leaves there.
pub fn sentinel_amps(d: &Design) -> Vec<(PinRef, f64)> {
    let users = [("mcu.VDD", "mcu.VSS", 4.5e-3), ("oled.VCC", "oled.GND", 12e-3), ("env.VDD", "env.VSS", 0.3e-3)];
    let mut all = Vec::new();
    for (from, to, amps) in users {
        all.extend([(pin(d, from), amps), (pin(d, to), -amps)]);
    }
    // The transistor returns what the sounder takes.
    all.extend([(pin(d, "buzzer.bz.P"), 7e-3), (pin(d, "buzzer.q.S"), -7e-3)]);
    let total: f64 = all.iter().map(|x| x.1).filter(|a| *a > 0.0).sum();
    all.extend([
        (pin(d, "usb.ldo.VOUT"), -total),
        (pin(d, "usb.ldo.VIN"), total),
        (pin(d, "usb.j.VBUS"), -total),
        (pin(d, "usb.j.GND"), total),
    ]);
    all
}

/// Everything there is to say about a board.
pub fn report(d: &Design, l: &Layout, watts: &[f64], amps: &[(PinRef, f64)], runs: &[SimReport]) -> PhysicsReport {
    PhysicsReport {
        thermal: Some(nihilo_physics::heat(d, l, watts, d.limits.ambient_c.max)),
        lasting: None,
        endurance: None,
        ten_minutes: None,
        seldom: Vec::new(),
        winds: Vec::new(),
        calms: Vec::new(),
        rails: nihilo_physics::rail_drop(d, l, amps),
        said_of_ground: None,
        shunts: Vec::new(),
        stated: nihilo_physics::stated(d, runs),
        from_nowhere: nihilo_physics::from_nowhere(d, runs),
        hot_loops: nihilo_physics::hot_loops(d, l, runs),
        spacings: nihilo_physics::spacings(d, l, runs),
        contacts: nihilo_physics::contacts(d, runs),
        edges: nihilo_physics::edges(d, runs),
        emissions: nihilo_physics::emissions(d, l, runs),
    }
}

pub fn show(d: &Design, r: &PhysicsReport) {
    if let Some(t) = &r.thermal {
        let hottest = t.board_c.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        println!("room {:.0} C, inside {:.1} C, board up to {hottest:.1} C, imbalance {:.1e}", t.ambient_c, t.inside_c, t.imbalance);
        for p in t.parts.iter().filter(|p| p.watts > 0.0) {
            let name = &d.parts[p.part].path;
            println!("{name:14} {:7.4} W  board {:6.2} C  junction {:6.2} C  limit {:?}", p.watts, p.board_c, p.junction_c, p.limit_c);
        }
    }
    for x in &r.rails {
        let (lost, dense) = (x.worst_volts * 1e3, x.amps_per_mm);
        println!("{:14} {:6.4} A  {lost:7.3} mV at {}, {dense:.3} A/mm", d.nets[x.net].name, x.amps, d.pin_path(x.at));
    }
    for e in &r.edges {
        let (rise, fall) = (e.rise_seconds * 1e9, e.fall_seconds * 1e9);
        let (high, low) = (e.high_margin_volts, e.low_margin_volts);
        println!(
            "{:14} rise {rise:.1} ns, fall {fall:.1} ns of {:?}, margins {high:.2?} V {low:.2?} V",
            d.nets[e.net].name, e.limit_seconds
        );
    }
    for e in &r.emissions {
        println!("{:14} {:6.1} MHz {:6.1} of {:4.1} dBuV/m", d.nets[e.net].name, e.hertz / 1e6, e.dbuv_per_m, e.limit_dbuv_per_m);
    }
}

/// How far the estimate of a field lies above an exact solution, in decibels. Not as far
/// as what is called an error, and not much below.
pub fn decibels(what: &str, estimate: f64, exact: f64) -> f64 {
    let over = 20.0 * (estimate / exact).log10();
    println!("{what}: {estimate:.3} mV/m instead of {exact}, {over:+.1} dB");
    assert!((-6.0..20.0).contains(&over), "{what}: {over:+.1} dB");
    over
}

/// Mean and standard deviation.
pub fn spread(what: &str, all: &[f64]) -> (f64, f64) {
    let count = all.len() as f64;
    let mean = all.iter().sum::<f64>() / count;
    let deviation = (all.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / count).sqrt();
    let ends = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |e, x| (e.0.min(*x), e.1.max(*x)));
    println!("{count} {what}: {mean:+.1} dB on average, standard deviation {deviation:.1}, {:+.1} to {:+.1}", ends.0, ends.1);
    (mean, deviation)
}
