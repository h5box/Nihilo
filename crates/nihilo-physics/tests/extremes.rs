//! Boards at the ends of what there can be.

mod support;

use nihilo_ir::*;
use nihilo_physics::*;
use support::*;

/// A board of any size with some lands of the given size on a supply net.
fn board(size: (f64, f64), land: (f64, f64), lands: usize) -> Design {
    let parts: String = (0..lands).map(|i| format!("p{i}: Lug; p{i}.P -- V\n")).collect();
    let mut d = design(&format!("{}device T {{ net V 3.3V; net GND ground; {parts} }}", lug("Lug", land.0, land.1)));
    (d.board.width_mm, d.board.height_mm) = size;
    d
}

/// Everything there is to compute, without a panic and with sensible numbers.
fn complete(d: &Design, l: &Layout, watts: &[f64], amps: &[(PinRef, f64)], runs: &[SimReport]) -> PhysicsReport {
    let r = report(d, l, watts, amps, runs);
    let t = r.thermal.as_ref().unwrap();
    assert_eq!(t.board_c.len(), t.columns * t.rows);
    assert!(t.board_c.iter().all(|c| c.is_finite()) && t.parts.iter().all(|p| p.junction_c.is_finite() && p.board_c.is_finite()));
    assert!(t.imbalance < 1e-3, "{}", t.imbalance);
    assert!(r.rails.iter().all(|x| x.worst_volts.is_finite() && x.amps_per_mm.is_finite()));
    assert!(r.emissions.iter().all(|e| e.dbuv_per_m.is_finite()));
    findings(d, &r);
    r
}

#[test]
fn nothing_at_all() {
    let d = board((40.0, 30.0), (1.0, 1.0), 2);
    let r = complete(&d, &Layout::default(), &[], &[], &[]);
    let t = r.thermal.unwrap();
    assert!(t.board_c.iter().all(|c| f64::from(*c) == d.limits.ambient_c.max) && t.parts.is_empty() && t.imbalance == 0.0);
    assert!(r.rails.is_empty() && r.edges.is_empty() && r.emissions.is_empty());
}

#[test]
fn no_power() {
    let (d, l) = sentinel();
    let t = heat(&d, &l, &vec![0.0; d.parts.len()], 23.0);
    assert!(t.board_c.iter().all(|c| *c == 23.0) && t.inside_c == 23.0 && t.imbalance == 0.0);
    assert!(t.parts.iter().all(|p| p.board_c == 23.0 && p.junction_c == 23.0));
    let still = quiet_run(&d, 1.0);
    assert!(edges(&d, std::slice::from_ref(&still)).is_empty() && emissions(&d, &l, &[still]).is_empty());
    assert!(rail_drop(&d, &l, &[]).is_empty());
}

/// Nothing but a part and its pads.
#[test]
fn no_copper() {
    let d = board((40.0, 30.0), (1.0, 1.0), 2);
    let mut l = Layout::default();
    put(&d, &mut l, &[("p0", 10.0, 10.0, 0.0), ("p1", 30.0, 20.0, 0.0)]);
    let amps = [(pin(&d, "p0.P"), -0.1), (pin(&d, "p1.P"), 0.1)];
    let mut watts = vec![0.0; d.parts.len()];
    watts[part(&d, "p0")] = 0.05;
    let r = complete(&d, &l, &watts, &amps, &[]);
    assert_eq!(r.rails[0].worst_volts, 3.3, "nothing connects the two");
    assert!(findings(&d, &r).0.iter().any(|f| f.code == "P002" && f.message.contains("no copper")));
}

/// Boards smaller than a cell, with a land as large as the board and larger.
#[test]
fn one_cell() {
    for (side, land) in [(1.0, 1.0), (0.4, 0.4), (1.0, 5.0), (3.0, 0.2)] {
        let d = board((side, side), (land, land), 1);
        let mut l = Layout::default();
        put(&d, &mut l, &[("p0", side / 2.0, side / 2.0, 0.0)]);
        let mut watts = vec![0.0; d.parts.len()];
        watts[part(&d, "p0")] = 0.01;
        let r = complete(&d, &l, &watts, &[(pin(&d, "p0.P"), 0.1)], &[]);
        let t = r.thermal.unwrap();
        assert_eq!((t.columns, t.rows), (side.ceil() as usize, side.ceil() as usize));
        assert!(t.parts[0].board_c > d.limits.ambient_c.max + 10.0, "{t:?}");
    }
}

/// The largest board the factory makes, 670 x 600 mm.
#[test]
fn a_huge_board() {
    let d = board((670.0, 600.0), (3.0, 3.0), 6);
    let mut l = Layout::default();
    let spots: Vec<(String, f64, f64)> = (0..6).map(|i| (format!("p{i}"), 60.0 + 110.0 * i as f64, 50.0 + 95.0 * i as f64)).collect();
    let spots: Vec<(&str, f64, f64, f64)> = spots.iter().map(|(p, x, y)| (p.as_str(), *x, *y, 0.0)).collect();
    put(&d, &mut l, &spots);
    let v = net(&d, "V");
    l.tracks.push(Track { net: v, layer: Copper(0), width_mm: 2.0, from: (60.0, 50.0), to: (610.0, 525.0) });
    l.pours = vec![Pour { net: d.ground, layer: Copper(1), polygons: vec![rectangle(1.0, 1.0, 668.0, 598.0)] }];
    let mut watts = vec![0.0; d.parts.len()];
    (0..6).for_each(|i| watts[part(&d, &format!("p{i}"))] = 1.0);
    let mut amps: Vec<(PinRef, f64)> = (1..6).map(|i| (pin(&d, &format!("p{i}.P")), 0.2)).collect();
    amps.push((pin(&d, "p0.P"), -1.0));
    let start = std::time::Instant::now();
    let r = complete(&d, &l, &watts, &amps, &[]);
    println!("{:.1} s", start.elapsed().as_secs_f64());
    // 2 mm of track in 35 um; the current falls from land to land, and lands of
    // 3 mm carry it on half a side at either end.
    let ohms = 1.724e-8 * (1.0 + 3.93e-3 * (d.limits.ambient_c.max - 20.0)) / 35e-6 / 2.0;
    let between = 110f64.hypot(95.0) * (1.0 - 3.0 / 110.0);
    let exact = ohms * between * (1.0 + 0.8 + 0.6 + 0.4 + 0.2);
    assert!((r.rails[0].worst_volts / exact - 1.0).abs() < 0.03, "{} {exact}", r.rails[0].worst_volts);
}

/// A part that hides the whole board under its body, and one whose land does.
#[test]
fn parts_as_large_as_the_board() {
    let source = "part Lid { class display; pin 1 A passive; pin 2 B passive
        footprint \"Lid\" { pad 1 tht circle 1.6mm x 1.6mm at -5mm 0mm drill 0.9mm; pad 2 tht circle 1.6mm x 1.6mm at 5mm 0mm drill 0.9mm }
        body 60mm x 50mm x 3mm at 0mm 0mm 2mm leads 3mm }
        device T { net V 3.3V; net GND ground; m: Lid; m.A -- V; m.B -- GND }";
    let mut d = design(source);
    (d.board.width_mm, d.board.height_mm) = (30.0, 20.0);
    let mut l = Layout::default();
    put(&d, &mut l, &[("m", 15.0, 10.0, 0.0)]);
    let mut watts = vec![0.0; d.parts.len()];
    watts[part(&d, "m")] = 0.5;
    for enclosure in [None, Some(EnclosureSpec::default())] {
        d.enclosure = enclosure;
        let t = complete(&d, &l, &watts, &[], &[]).thermal.unwrap();
        let room = d.limits.ambient_c.max;
        assert!(t.parts[0].junction_c > t.parts[0].board_c && t.parts[0].board_c > room + 5.0, "{:?}", t.parts);
    }
    let d = board((20.0, 20.0), (60.0, 60.0), 1);
    let mut l = Layout::default();
    put(&d, &mut l, &[("p0", 10.0, 10.0, 0.0)]);
    let t = complete(&d, &l, &vec![0.5; d.parts.len()], &[(pin(&d, "p0.P"), 1.0)], &[]).thermal.unwrap();
    let (low, high) = t.board_c.iter().fold((f32::MAX, f32::MIN), |(a, b), c| (a.min(*c), b.max(*c)));
    assert!(high - low < 0.5, "evenly heated copper: {low} {high}");
}

/// Beside the board, below it, and with nonsense for a power.
/// A module of 4 W on a socket for surface mounting gives most of it to the air, as one on leads
/// does that lead as much heat; on the board itself all of it warms the board.
#[test]
fn a_module_on_a_socket() {
    let warm = |pad: &str, rating: &str, gap: f64| {
        let d = design(&format!(
            "part Socket {{ class connector; pin 1 P passive; {rating}
                footprint \"SOCKET\" {{ pad 1 {pad}; courtyard 40mm x 30mm }}; body 40mm x 30mm x 10mm at 0mm 0mm {gap}mm leads 3mm }}
            device T {{ net V 3.3V; net GND ground; s: Socket; s.P -- V; board {{ size 80mm x 60mm }} }}"
        ));
        let mut l = Layout::default();
        put(&d, &mut l, &[("s", 40.0, 30.0, 0.0)]);
        let r = heat(&d, &l, &[4.0], 25.0);
        assert!(r.imbalance < 1e-3);
        (r.parts[0].junction_c, r.parts[0].board_c)
    };
    // Brass of half the hole's 2 mm x 2 mm, 4 mm long, 110 W/mK: 18.2 K/W.
    let leads = warm("tht rect 6mm x 6mm at 0mm 0mm drill 2mm", "", 4.0);
    let socket = warm("rect 6mm x 6mm at 0mm 0mm", "rating { theta-jb 18.2C/W }", 4.0);
    let flat = warm("rect 6mm x 6mm at 0mm 0mm", "rating { theta-jb 18.2C/W }", 0.0);
    // Holes for its screws are no pads that heat could go through, however large.
    let screwed = warm("rect 6mm x 6mm at 0mm 0mm; hole 10mm at 12mm 0mm", "rating { theta-jb 18.2C/W }", 4.0);
    assert!((screwed.0 - socket.0).abs() < 1.0 && (screwed.1 - socket.1).abs() < 1.0, "{screwed:?} {socket:?}");
    println!("inside and board: {leads:.1?} on leads, {socket:.1?} on a socket, {flat:.1?} on the board");
    assert!((leads.0 - socket.0).abs() < 0.02 * (leads.0 - 25.0));
    assert!(socket.0 < flat.0 - 40.0 && socket.1 < flat.1 - 40.0);
}

#[test]
fn odd_places_and_powers() {
    let d = board((20.0, 20.0), (1.0, 1.0), 4);
    let mut l = Layout::default();
    put(&d, &mut l, &[("p0", -30.0, 5.0, 0.0), ("p1", 20.0, 20.0, 45.0), ("p2", 5.0, 5.0, 0.0), ("p3", 5.0, 5.0, 0.0)]);
    let last = l.placements.len() - 1;
    l.placements[last].face = Face::Bottom;
    let mut watts = vec![0.0; d.parts.len()];
    watts[part(&d, "p0")] = 0.1;
    watts[part(&d, "p1")] = f64::NAN;
    // A part that cools, as a Peltier element does.
    watts[part(&d, "p2")] = -0.02;
    watts[part(&d, "p3")] = 0.1;
    let mut d = d;
    for enclosure in [None, Some(EnclosureSpec::default())] {
        d.enclosure = enclosure;
        let amps = [(pin(&d, "p0.P"), 0.1), (pin(&d, "p2.P"), -0.1), (pin(&d, "p3.P"), f64::NAN)];
        let t = complete(&d, &l, &watts, &amps, &[]).thermal.unwrap();
        assert!(t.parts[0].junction_c > d.limits.ambient_c.max + 5.0, "gives its heat to the air: {:?}", t.parts);
    }
}

/// Runs of another design, or cut short, must not be looked up out of bounds.
#[test]
fn runs_that_do_not_fit() {
    let (d, l) = sentinel();
    let mut run = sentinel_run(&d);
    run.nodes[0].nets.truncate(5);
    run.nodes[0].parts.clear();
    edges(&d, std::slice::from_ref(&run));
    emissions(&d, &l, std::slice::from_ref(&run));
    run.nodes.clear();
    run.seconds = 0.0;
    assert!(edges(&d, std::slice::from_ref(&run)).is_empty() && emissions(&d, &l, &[run]).is_empty());
}
