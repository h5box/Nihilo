//! Every rule on a board drawn by hand, once just inside its limit and once just
//! outside. All numbers are worked out here, none is taken from the rule check.

#[path = "drc/bench.rs"]
mod bench;
#[path = "drc/board.rs"]
mod board;

use bench::{Bench, G, S, T, V, bench, pad, rect};
use nihilo_geom::Shape;
use nihilo_geom::surface::letters;
use nihilo_ir::*;

/// What may be missing: 0.0005 mm.
const JUST_INSIDE: f64 = 0.0004;
const JUST_OUTSIDE: f64 = 0.0006;

/// A board whose rule asks for `must`: right with a little less, wrong with a little
/// less than that, and then the numbers are told.
#[track_caller]
fn limit(code: &str, must: f64, make: impl Fn(&mut Bench, f64)) {
    let with = |is: f64| {
        let mut b = bench();
        make(&mut b, is);
        b
    };
    with(must).is_right();
    with(must - JUST_INSIDE).is_right();
    let found = with(must - JUST_OUTSIDE).is_wrong(code);
    let number = |key: &str| found.data[key].as_f64().unwrap_or_else(|| panic!("no {key} in {}", found.data));
    assert!((number("is_mm") - (must - JUST_OUTSIDE)).abs() < 2e-5, "{}", found.data);
    assert!((number("must_mm") - must).abs() < 1e-9, "{}", found.data);
}

/// The same for a place where something must not be, whatever the numbers are.
#[track_caller]
fn border(code: &str, make: impl Fn(&mut Bench, f64)) {
    for (overlap, wrong) in [(-1.0, false), (0.0, false), (JUST_INSIDE, false), (JUST_OUTSIDE, true), (0.1, true)] {
        let mut b = bench();
        make(&mut b, overlap);
        if wrong { drop(b.is_wrong(code)) } else { b.is_right() }
    }
}

#[test]
fn the_bench_is_right() {
    bench().is_right();
}

/// A cut-out is an edge: for tracks, for areas and for parts.
#[test]
fn copper_to_cutouts() {
    let cut = |b: &mut Bench, y_mm: f64| {
        b.d.board.cutouts.push(Cutout { x_mm: 20.0, y_mm, w_mm: 6.0, h_mm: 2.0, corner_mm: 1.0, rot_deg: 0.0 });
    };
    limit("F012", 0.5, |b, gap| cut(b, S + 0.1 + gap + 1.0));
    limit("F012", 0.5, |b, gap| {
        b.via(T, 20.0, T);
        b.pour(T, Face::Bottom, vec![rect(15.0, 20.5, 25.0, 24.0)]);
        cut(b, 24.0 + gap + 1.0);
    });
    let mut b = bench();
    b.d.board.cutouts.push(Cutout { x_mm: 12.5, y_mm: 15.0, w_mm: 4.0, h_mm: 1.0, corner_mm: 0.5, rot_deg: 0.0 });
    assert!(b.codes().contains(&"F020".to_string()), "{:?}", b.codes());
}

/// The same for an outline with a notch.
#[test]
fn copper_and_holes_to_an_outline() {
    // From below a notch reaches up to `y` in the middle of the board.
    let notch = |b: &mut Bench, y: f64| {
        let corners = [(0.0, 0.0), (14.0, 0.0), (16.0, y), (24.0, y), (26.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)];
        b.d.board.outline = corners.map(|(x_mm, y_mm)| Corner { x_mm, y_mm, r_mm: 0.0 }).to_vec();
    };
    limit("F012", 0.5, |b, gap| notch(b, V - 0.1 - gap));
    limit("F012", 0.5, |b, gap| {
        b.via(V, 20.0, V);
        b.pour(V, Face::Bottom, vec![rect(15.0, 6.0, 25.0, 9.5)]);
        notch(b, 6.0 - gap);
    });
    limit("F012", 0.3, |b, gap| {
        b.screw(20.0, 6.0);
        notch(b, 6.0 - 1.1 - gap);
    });
}

/// A pin that takes its voltage at one pad may share copper with nothing else on the way.
#[test]
fn a_sensing_pin_is_alone() {
    // Four pads on T: the current goes from a3 over b3 to b4, a4 measures at b4.
    let sensing = || {
        let mut b = bench();
        let (s, t) = (b.net(S), b.net(T));
        b.cut(S);
        b.d.parts.iter_mut().take(2).for_each(|p| p.pins[2] = Some(t));
        let moved = std::mem::take(&mut b.d.nets[s].pins);
        b.d.nets[t].pins.extend(moved);
        b.d.nets[t].pins.sort();
        b.lay(T, Face::Top, &[(10.0, S), (30.0, S), (30.0, T)]);
        let [pin, at] = [0, 1].map(|part| PinRef { part, pin: 3 });
        b.d.taps.push(Tap { pin, at, origin: None });
        b
    };
    sensing().is_right();
    // Beside it, from pad to pad.
    let mut b = sensing();
    b.lay(T, Face::Top, &[(10.0, S), (10.0, T)]);
    let found = b.is_wrong("F024");
    assert_eq!(found.message, "a.P4 is to take its voltage at b.P4 alone, but its copper reaches a.P3 and b.P3 on another way");
    // To the track that carries the current, just before the pad.
    let mut b = sensing();
    b.cut(T);
    b.lay(T, Face::Top, &[(10.0, S), (30.0, S), (30.0, T)]);
    b.lay(T, Face::Top, &[(10.0, T), (28.0, T), (28.0, 19.0), (30.0, 19.0)]);
    b.is_wrong("F024");
    // Through an area on the other side.
    let mut b = sensing();
    b.via(T, 15.0, T);
    b.via(T, 15.0, S);
    b.pour(T, Face::Bottom, vec![rect(14.0, 16.0, 16.0, 22.0)]);
    b.is_wrong("F024");
}

/// Volts between two nets ask for more than the rules do: by table 6-1 of IPC-2221.
#[test]
fn copper_by_voltage() {
    let volts = |b: &mut Bench, net: f64, volts: f64| {
        let id = b.net(net);
        b.d.nets[id].class.peak_volts = Some(volts);
    };
    limit("F010", 0.3, |b, gap| {
        volts(b, S, 48.0);
        b.detour(S, G + 0.2 + gap);
    });
    // Both sides of ground add up: 60 V, still the same row; 160 V are more.
    limit("F010", 0.8, |b, gap| {
        volts(b, S, 80.0);
        volts(b, T, -80.0);
        b.detour(S, T - 0.2 - gap);
    });
    // Up to 30 V nothing changes.
    limit("F010", 0.2, |b, gap| {
        volts(b, S, 30.0);
        b.detour(S, G + 0.2 + gap);
    });
    let mut b = bench();
    volts(&mut b, S, 48.0);
    b.detour(S, G + 0.2 + 0.25);
    let found = b.is_wrong("F010");
    assert!(found.help.as_deref().unwrap_or_default().contains("48 V between them; with `clearance 0.3mm`"), "{found:?}");
}

/// Pins as close as their maker made them leave no room for more between the tracks that lead away.
#[test]
fn pins_by_voltage() {
    // The pads of G and S are 0.3 mm apart; the track of G lies 0.25 mm from that of S.
    let leaves = |bend: f64| {
        let mut b = bench();
        let id = b.net(S);
        b.d.nets[id].class.peak_volts = Some(48.0);
        b.comb(0).pads[1..3].iter_mut().for_each(|p| p.h = 3.7);
        b.cut(G);
        b.lay(G, Face::Top, &[(10.0, 14.8), (bend, 14.8), (bend, G), (30.0, G)]);
        b
    };
    leaves(10.7).is_right();
    // Further away it could keep away, and so could one that comes from elsewhere.
    let mut far = leaves(12.0);
    far.lay(S, Face::Top, &[(10.0, 15.25), (12.0, 15.25)]);
    far.is_wrong("F010");
    let mut other = leaves(10.7);
    other.cut(G);
    other.comb(0).pads[1].h = 1.0;
    other.lay(G, Face::Top, &[(10.0, G), (30.0, G)]);
    other.lay(G, Face::Top, &[(9.0, G), (9.0, 14.8), (11.0, 14.8), (11.0, G)]);
    other.is_wrong("F010");
    // Nor does it allow less than `clearance`.
    let mut close = leaves(10.7);
    close.d.board.rules.clearance_mm = 0.27;
    close.is_wrong("F010");
}

/// Two tracks as wide and as close as their impedance asks for are a pair.
#[test]
fn pairs_side_by_side() {
    let laid = |more: f64, ohms: f64| {
        let mut b = bench();
        let nets = [b.net(S), b.net(T)];
        b.d.pairs.push(NetPair { nets, ohms, skew_mm: NetPair::SKEW_MM, origin: None });
        let form = nihilo_geom::classes::pair_form(&b.d.board, Copper::TOP, ohms);
        b.l.tracks.retain(|t| !nets.contains(&t.net));
        let y = [S + 2.0 - (form.width_mm + form.gap_mm + more) / 2.0, S + 2.0 + (form.width_mm + form.gap_mm + more) / 2.0];
        for ((net, end), y) in [(S, S), (T, T)].into_iter().zip(y) {
            b.lay(net, Face::Top, &[(10.0, end), (11.0, y), (29.0, y), (30.0, end)]);
        }
        b.l.tracks.iter_mut().filter(|t| nets.contains(&t.net)).for_each(|t| t.width_mm = form.width_mm);
        let found = b.found().0.into_iter().find(|x| x.code == "F023");
        (found, b)
    };
    let (none, b) = laid(0.0, 90.0);
    assert!(none.is_none(), "{none:?}");
    b.is_right();
    let (found, _) = laid(0.1, 90.0);
    let found = found.expect("0.1 mm more between them is another impedance");
    assert_eq!((found.severity, found.data["paired_mm"].as_f64()), (Severity::Error, Some(0.0)), "{found:?}");
    // No track that fits between plugs has so few.
    assert!(laid(0.0, 20.0).0.unwrap().message.contains("cannot get 20 ohm"));
}

/// S and T as a pair of 90 ohm on a board with four layers, ground below them.
fn paired() -> (Bench, [f64; 2], f64) {
    let mut b = bench();
    b.d.board.layers = 4;
    let nets = [b.net(S), b.net(T)];
    b.d.pairs.push(NetPair { nets, ohms: 90.0, skew_mm: 0.2, origin: None });
    let form = nihilo_geom::classes::pair_form(&b.d.board, Copper::TOP, 90.0);
    let half = (form.width_mm + form.gap_mm) / 2.0;
    b.l.tracks.clear();
    for y in [V, G] {
        b.lay(y, Face::Top, &[(10.0, y), (30.0, y)]);
    }
    b.l.vias.push(Via { net: b.net(G), x_mm: 20.0, y_mm: G, drill_mm: 0.3, diameter_mm: 0.6 });
    b.l.pours.push(Pour { net: b.net(G), layer: Copper(1), polygons: vec![rect(1.0, 1.0, 39.0, 29.0)] });
    (b, [S + 2.0 - half, S + 2.0 + half], form.width_mm)
}

fn run(b: &mut Bench, net: f64, layer: u8, width_mm: f64, points: &[(f64, f64)]) {
    let net = b.net(net);
    b.l.tracks.extend(points.windows(2).map(|w| Track { net, layer: Copper(layer), width_mm, from: w[0], to: w[1] }));
}

/// What is found besides the way from the pads of the bench, which are farther apart than
/// those of any plug.
fn besides(b: &Bench) -> Diags {
    let mut found = b.found();
    found.0.retain(|x| x.code != "F023");
    found
}

/// One of a pair may be longer than the other by what `within` says, and no more.
#[test]
fn pairs_equally_long() {
    // Two bends more in one of them, between two pieces that belong together.
    for (more, right) in [(0.19, true), (0.21, false)] {
        let (mut b, [low, high], w) = paired();
        run(&mut b, S, 0, w, &[(10.0, S), (11.5, low), (28.5, low), (30.0, S)]);
        // Out by h and back at 45 degrees is 2 h (sqrt(2) - 1) longer.
        let h = more / (2.0 * (2f64.sqrt() - 1.0));
        run(
            &mut b,
            T,
            0,
            w,
            &[(10.0, T), (11.5, high), (20.0, high), (20.0 + h, high + h), (20.0 + 2.0 * h, high), (28.5, high), (30.0, T)],
        );
        if right {
            assert_eq!(besides(&b).0, []);
        } else {
            let found = besides(&b).0.remove(0);
            assert_eq!(found.code, "F025");
            assert!((found.data["differ_mm"].as_f64().unwrap() - more).abs() < 1e-6, "{found:?}");
        }
    }
}

/// Both change the layer side by side, with ground beside them.
#[test]
fn pairs_through_the_board() {
    let told = |b: &Bench, what: &str| {
        let found = besides(b);
        assert!(found.0.len() == 1 && found.0[0].code == "F026", "{found:?}");
        found.0[0].message.contains(what)
    };
    let through = |shift: f64, ground: Option<f64>| {
        let (mut b, [low, high], w) = paired();
        // Room for two vias next to each other.
        let (down, up) = (S + 2.0 - 0.45, S + 2.0 + 0.45);
        for (net, y, far, x) in [(S, low, down, 20.0), (T, high, up, 20.0 + shift)] {
            let out = (y - far).abs();
            run(&mut b, net, 0, w, &[(10.0, net), (11.5, y), (x - out, y), (x, far)]);
            run(&mut b, net, 3, w, &[(x, far), (x + out, y), (28.5, y), (28.5, far)]);
            run(&mut b, net, 0, w, &[(28.5, far), (30.0, net)]);
            b.via(net, x, far);
            b.via(net, 28.5, far);
        }
        // Ground stays away from the holes of the pair.
        let hole = |x0: f64, x1: f64| {
            let r = rect(x0 - 0.6, down - 0.6, x1 + 0.6, up + 0.6).outer;
            r.into_iter().rev().collect::<Vec<_>>()
        };
        let sheet = Polygon { outer: rect(1.0, 1.0, 39.0, 29.0).outer, holes: vec![hole(20.0, 20.0 + shift), hole(28.5, 28.5)] };
        b.l.pours = [1, 2].map(|layer| Pour { net: b.net(G), layer: Copper(layer), polygons: vec![sheet.clone()] }).into();
        for x in ground.into_iter().chain([28.5]) {
            b.via(G, x, S + 2.0 + 1.5);
        }
        b
    };
    assert_eq!(besides(&through(0.0, Some(20.0))).0, []);
    // The other via is 0.9 mm across and 1.7 or 1.9 mm along.
    assert_eq!(besides(&through(1.7, Some(20.0))).0, []);
    assert!(told(&through(1.9, Some(20.0)), "alone"));
    assert!(told(&through(0.0, Some(14.0)), "without a way for the current"));
}

/// The plane below a pair has no gap.
#[test]
fn pairs_over_a_plane() {
    let over = |gap: f64| {
        let (mut b, [low, high], w) = paired();
        run(&mut b, S, 0, w, &[(10.0, S), (11.5, low), (28.5, low), (30.0, S)]);
        run(&mut b, T, 0, w, &[(10.0, T), (11.5, high), (28.5, high), (30.0, T)]);
        // Joined below, away from the pair.
        let outer =
            vec![(1.0, 1.0), (39.0, 1.0), (39.0, 29.0), (20.0 + gap, 29.0), (20.0 + gap, 15.0), (20.0, 15.0), (20.0, 29.0), (1.0, 29.0)];
        b.l.pours[0].polygons = vec![outer.into()];
        b
    };
    let found = over(0.3).is_wrong("F027");
    assert!((found.data["open_mm"].as_f64().unwrap() - 0.6).abs() < 0.21, "{found:?}");
    let (mut b, [low, high], w) = paired();
    run(&mut b, S, 0, w, &[(10.0, S), (11.5, low), (28.5, low), (30.0, S)]);
    run(&mut b, T, 0, w, &[(10.0, T), (11.5, high), (28.5, high), (30.0, T)]);
    b.is_right();
    b.l.pours.clear();
    b.is_wrong("F027");
}

#[test]
fn copper_to_copper() {
    // Track to track, to a pad without a net, to a via, to an area.
    limit("F010", 0.2, |b, gap| b.detour(S, G + 0.2 + gap));
    limit("F010", 0.2, |b, gap| {
        b.comb(0).pads.push(pad("9", PadKind::Smd, (10.0, 6.0), (1.0, 1.0), None));
        b.detour(S, V + 6.0 + 0.5 + 0.1 + gap);
    });
    limit("F010", 0.2, |b, gap| {
        b.via(G, 20.0, G);
        b.detour(S, G + 0.3 + 0.1 + gap);
    });
    limit("F010", 0.2, |b, gap| b.pour(G, Face::Top, vec![rect(16.0, 12.0, 24.0, S - 0.1 - gap)]));
    // Two areas on the other side.
    limit("F010", 0.2, |b, gap| {
        b.via(G, 20.0, G);
        b.via(S, 20.0, S);
        b.pour(G, Face::Bottom, vec![rect(16.0, 12.0, 24.0, 15.0)]);
        b.pour(S, Face::Bottom, vec![rect(16.0, 15.0 + gap, 24.0, 18.0)]);
    });
    // In a hole of an area.
    limit("F010", 0.2, |b, gap| {
        b.via(S, 20.0, S);
        b.via(G, 20.0, G);
        let hole = vec![(18.0, 16.0), (18.0, 18.0), (20.0 + 0.3 + gap, 18.0), (20.0 + 0.3 + gap, 16.0)];
        b.pour(G, Face::Bottom, vec![Polygon { outer: rect(12.0, 12.0, 28.0, 20.0).outer, holes: vec![hole] }]);
    });
    // Its own value in the source.
    limit("F010", 0.35, |b, gap| {
        b.d.board.rules.clearance_mm = 0.35;
        b.detour(S, G + 0.2 + gap);
    });
    // The factory has the last word, and wants more between two surface pads.
    limit("F010", 0.1, |b, gap| {
        b.d.board.rules.clearance_mm = 0.05;
        b.detour(S, G + 0.2 + gap);
    });
    limit("F010", 0.15, |b, gap| {
        b.d.board.rules.clearance_mm = 0.1;
        b.extra(PadKind::Smd, (10.0, T + 1.0 + gap), (1.0, 1.0), None);
    });
}

#[test]
fn the_project_asks_for_what_the_factory_wants() {
    let mut b = bench();
    let rules = &mut b.d.board.rules;
    (rules.clearance_mm, rules.track_mm, rules.edge_mm) = (0.05, 0.05, 0.3);
    let project: serde_json::Value = serde_json::from_slice(&nihilo_fab::kicad_project(&b.d, &b.l)[1].1).unwrap();
    let rules = &project["board"]["design_settings"]["rules"];
    assert_eq!([&rules["min_clearance"], &rules["min_track_width"], &rules["min_copper_edge_clearance"]], [0.1, 0.1, 0.3]);
}

#[test]
fn pads_of_one_pin_may_touch() {
    let mut b = bench();
    // Two pads of pin 4, which leads nowhere, overlap. A third without a pin is too much.
    b.d.parts.iter_mut().take(2).for_each(|part| part.pins[3] = None);
    let t = b.net(T);
    b.cut(T);
    b.d.nets[t].pins.clear();
    b.comb(0).pads.push(pad("4", PadKind::Smd, (0.5, 12.0), (1.0, 1.0), None));
    b.is_right();
    b.comb(0).pads.push(pad("9", PadKind::Smd, (1.0, 12.0), (1.0, 1.0), None));
    assert_eq!(b.is_wrong("F016").data["places"].as_array().unwrap().len(), 1);
}

#[test]
fn nets_that_touch() {
    // From the side, from edge to edge, across, and an area on top of a track.
    for y in [G + 0.2, G + 0.1, G] {
        let mut b = bench();
        b.detour(S, y);
        let found = b.is_wrong("F016");
        assert!(found.subject.contains(&"S".to_string()) && found.subject.contains(&"G".to_string()));
    }
    let mut b = bench();
    b.pour(G, Face::Top, vec![rect(16.0, 12.0, 24.0, 18.0)]);
    b.is_wrong("F016");
    // A via carries a net to an area of another on the far side.
    let mut b = bench();
    b.via(S, 20.0, S);
    b.via(G, 20.0, G);
    b.pour(G, Face::Bottom, vec![rect(16.0, 12.0, 24.0, 18.0)]);
    let found = b.is_wrong("F016");
    assert_eq!(found.data["layer"], "bottom");
    assert_eq!(found.data["at"][0].as_f64().unwrap().round(), 20.0);
}

#[test]
fn copper_to_holes() {
    // A peg without copper below the track.
    limit("F011", 0.2, |b, gap| b.extra(PadKind::Npth, (20.0, S - 0.1 - gap - 0.5), (1.0, 1.0), Some((1.0, 1.0))));
    limit("F011", 0.2, |b, gap| b.extra(PadKind::Npth, (20.0, S - 0.1 - gap - 0.5), (3.0, 1.0), Some((3.0, 1.0))));
    // On the other side of the board just as well.
    limit("F011", 0.2, |b, gap| {
        b.extra(PadKind::Npth, (20.0, 15.0), (1.0, 1.0), Some((1.0, 1.0)));
        b.via(G, 12.0, G);
        b.pour(G, Face::Bottom, vec![rect(11.0, 12.0, 28.0, 15.0 - 0.5 - gap)]);
    });
    // A plated hole counts too, where the rule asks for more than its pad gives.
    limit("F011", 0.4, |b, gap| {
        b.d.board.rules.hole_clearance_mm = 0.4;
        b.via(G, 20.0, G);
        b.detour(S, G + 0.15 + 0.1 + gap);
    });
    // Its own net may touch it.
    let mut b = bench();
    b.d.board.rules.hole_clearance_mm = 0.4;
    b.via(G, 20.0, G);
    b.is_right();
}

/// A board of four layers with ground inside, away from everything but what a test adds.
fn four(b: &mut Bench) {
    b.d.board.layers = 4;
}

/// Inside, the factory wants 0.3 mm to the hole of a pad and 0.2 mm to that of a via.
#[test]
fn copper_inside_to_plated_holes() {
    for (hole, must) in [(true, 0.3), (false, 0.2)] {
        let put = |layer: u8, gap: f64| {
            let mut b = bench();
            four(&mut b);
            // Pads wide enough on the surface, but so narrow that the hole counts.
            if hole {
                b.comb(0).pads.push(pad("9", PadKind::Tht, (10.0, 6.0), (0.62, 0.62), Some((0.6, 0.6))));
            } else {
                let v = b.via(G, 20.0, V + 6.0);
                (v.drill_mm, v.diameter_mm) = (0.6, 0.62);
            }
            b.d.board.rules.clearance_mm = 0.1;
            let y = V + 6.0 + 0.3 + 0.1 + gap;
            b.l.tracks.push(Track { net: b.net(S), layer: Copper(layer), width_mm: 0.2, from: (17.0, y), to: (23.0, y) });
            b.codes().iter().filter(|c| *c == "F011").count()
        };
        for layer in [1, 2] {
            assert_eq!([must, must - JUST_INSIDE, must - JUST_OUTSIDE].map(|gap| put(layer, gap)), [0, 0, 1], "{hole} on {layer}");
        }
        assert_eq!([0.2, 0.2 - JUST_OUTSIDE].map(|gap| put(3, gap)), [0, 1], "outside");
    }
}

/// Where a footprint wants no copper at all there is none inside either; what it keeps off
/// its surface alone may run there.
#[test]
fn keepouts_reach_inside() {
    let found = |all: bool, through: bool, layer: u8| {
        let mut b = bench();
        four(&mut b);
        b.keepout((18.0, V + 4.5, 22.0, V + 7.5), true, all, true);
        if through {
            b.through();
        }
        b.l.tracks.push(Track { net: b.net(S), layer: Copper(layer), width_mm: 0.2, from: (17.0, V + 6.0), to: (23.0, V + 6.0) });
        let found = b.found();
        found.0.iter().filter(|x| x.code == "F017").map(|x| x.data["layer"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!([0, 1, 2, 3].map(|layer| found(true, false, layer)), [vec!["top"], vec!["in1"], vec!["in2"], vec![]]);
    assert_eq!([0, 1, 2, 3].map(|layer| found(true, true, layer)), [vec!["top"], vec!["in1"], vec!["in2"], vec!["bottom"]]);
    assert_eq!([0, 1, 2, 3].map(|layer| found(false, false, layer)), [vec!["top"], vec![], vec![], vec![]]);
}

#[test]
fn copper_to_the_edge() {
    limit("F012", 0.5, |b, gap| b.detour(T, 30.0 - gap - 0.1));
    limit("F012", 0.5, |b, gap| b.pour(T, Face::Top, vec![rect(16.0, 20.5, 24.0, 30.0 - gap)]));
    limit("F012", 0.5, |b, gap| {
        b.via(T, 40.0 - gap - 0.3, T);
        b.lay(T, Face::Top, &[(30.0, T), (39.0, T)]);
    });
    // In a round corner.
    limit("F012", 0.5, |b, gap| {
        b.d.board.corner_mm = 6.0;
        let far = (6.0 - gap - 0.3) * std::f64::consts::FRAC_1_SQRT_2;
        b.via(T, 34.0 + far, 24.0 + far);
        b.lay(T, Face::Top, &[(30.0, T), (34.0 + far, 24.0 + far)]);
    });
    // Beyond the edge.
    let mut b = bench();
    b.detour(T, 31.0);
    assert!((b.is_wrong("F012").data["is_mm"].as_f64().unwrap() + 1.1).abs() < 1e-9);
}

#[test]
fn holes_to_the_edge() {
    limit("F012", 0.3, |b, wall| b.screw(40.0 - wall - 1.1, 25.0));
    // In a round corner.
    limit("F012", 0.3, |b, wall| {
        b.d.board.corner_mm = 6.0;
        let far = (6.0 - wall - 1.1) * std::f64::consts::FRAC_1_SQRT_2;
        b.screw(34.0 + far, 24.0 + far);
    });
    // The peg of a socket, which may stand closer to the edge than other parts.
    limit("F012", 0.3, |b, wall| {
        b.d.board.rules.edge_mm = 0.2;
        at_the_left_edge(b, 1.0);
        b.comb(0).pads.push(pad("9", PadKind::Npth, (wall + 0.6 - 1.0, 15.0), (1.2, 1.2), Some((1.2, 1.2))));
    });
    let mut b = bench();
    b.screw(39.5, 25.0);
    let found = b.is_wrong("F012");
    assert!(found.message.contains("a screw hole breaks through the edge of the board"), "{found:?}");
    assert!(found.help.as_ref().is_some_and(|h| h.contains("0.9 mm inwards with `screws .. inset`")), "{found:?}");
    // Of a part that does not fit on the board nothing more is told.
    let mut b = bench();
    b.extra(PadKind::Npth, (20.0, 29.5), (1.2, 1.2), Some((1.2, 1.2)));
    b.is_wrong("F020");
}

/// The left comb as a socket that faces the left edge, 1 mm from its middle to its mouth.
fn at_the_left_edge(b: &mut Bench, x_mm: f64) {
    b.comb(0).edge = Some(EdgeMount { faces: Side::Left, offset_mm: 1.0 });
    put_the_socket(b, Placement { part: 0, x_mm, y_mm: V, rot_deg: 0.0, face: Face::Top });
}

fn put_the_socket(b: &mut Bench, place: Placement) {
    b.l.placements[0] = place;
    for (i, y) in [V, G, S, T].into_iter().enumerate() {
        b.cut(y);
        b.lay(y, Face::Top, &[place.apply((0.0, 4.0 * i as f64)), (30.0, y)]);
    }
}

#[test]
fn hole_to_hole() {
    limit("F013", 0.5, |b, wall| {
        b.via(G, 18.0, G);
        b.via(G, 18.3 + wall, G);
    });
    // A round hole and the side of a slot, one plated and one not.
    limit("F013", 0.5, |b, wall| {
        b.extra(PadKind::Tht, (20.0, 25.0), (2.5, 1.5), Some((2.0, 1.0)));
        b.extra(PadKind::Npth, (20.0, 25.0 + 0.5 + 0.6 + wall), (1.2, 1.2), Some((1.2, 1.2)));
    });
}

#[test]
fn narrow_tracks_and_vias() {
    limit("F014", 0.2, |b, width| b.l.tracks.iter_mut().for_each(|t| t.width_mm = if t.from.1 == S { width } else { 0.2 }));
    limit("F014", 0.3, |b, drill| b.via(G, 20.0, G).drill_mm = drill);
    limit("F014", 0.6, |b, size| b.via(G, 20.0, G).diameter_mm = size);
    limit("F014", 0.15, |b, ring| {
        let v = b.via(G, 20.0, G);
        (v.diameter_mm, v.drill_mm) = (0.7, 0.7 - 2.0 * ring);
    });
}

#[test]
fn what_the_factory_cannot_make_of_a_package() {
    let place = (15.0, 25.0);
    // The ring of a round pad, and of an oblong one with a round hole and with a slot.
    limit("F014", 0.18, |b, ring| b.extra(PadKind::Tht, place, (1.4, 1.4), Some((1.4 - 2.0 * ring, 1.4 - 2.0 * ring))));
    limit("F014", 0.18, |b, ring| b.extra(PadKind::Tht, place, (2.4, 1.4), Some((1.4 - 2.0 * ring, 1.4 - 2.0 * ring))));
    limit("F014", 0.18, |b, ring| b.extra(PadKind::Tht, place, (3.0, 1.4), Some((2.6, 1.4 - 2.0 * ring))));
    limit("F014", 0.15, |b, hole| {
        b.d.board.thickness_mm = 1.0;
        b.extra(PadKind::Tht, place, (1.0, 1.0), Some((hole, hole)));
    });
    limit("F014", 0.5, |b, slot| b.extra(PadKind::Tht, place, (2.4, 1.4), Some((1.4, slot))));
    limit("F014", 1.2, |b, long| b.extra(PadKind::Tht, place, (2.4, 1.4), Some((long, 0.6))));
    limit("F014", 1.2, |b, long| b.extra(PadKind::Tht, place, (1.4, 2.4), Some((0.6, long))));
    limit("F014", 0.5, |b, hole| b.extra(PadKind::Npth, place, (hole, hole), Some((hole, hole))));
    limit("F014", 1.0, |b, slot| b.extra(PadKind::Npth, place, (2.4, slot), Some((2.4, slot))));
    limit("F014", 0.2, |b, width| b.extra(PadKind::Smd, place, (width, 1.0), None));
    // As much copper as a square of 0.25 mm has.
    limit("F014", 0.3125, |b, long| b.extra(PadKind::Smd, place, (0.2, long), None));
    border("F014", |b, less| b.extra(PadKind::Smd, place, (0.25 - less, 0.25 - less), None));
    limit("F014", 0.5, |b, hole| {
        b.screw(20.0, 5.0);
        b.d.board.holes[0].drill_mm = hole;
    });
}

#[test]
fn holes_too_deep_to_plate() {
    limit("F014", 0.2, |b, hole| {
        b.d.board.thickness_mm = 2.0;
        b.d.board.rules.via_drill_mm = 0.15;
        b.via(G, 20.0, G).drill_mm = hole;
    });
    limit("F014", 0.2, |b, hole| {
        b.d.board.thickness_mm = 2.0;
        b.extra(PadKind::Tht, (15.0, 25.0), (1.0, 1.0), Some((hole, hole)));
    });
    // Where the source asks for such vias, it has to be changed. KiCad hears of it too.
    let mut b = bench();
    b.d.board.thickness_mm = 2.0;
    (b.d.board.rules.via_mm, b.d.board.rules.via_drill_mm) = (0.25, 0.15);
    let v = b.via(G, 20.0, G);
    (v.diameter_mm, v.drill_mm) = (0.25, 0.15);
    let found = b.is_wrong("F014");
    assert!(found.help.as_ref().is_some_and(|h| h.contains("`via 0.3mm drill 0.2mm` in `rules`")), "{found:?}");
    let project: serde_json::Value = serde_json::from_slice(&nihilo_fab::kicad_project(&b.d, &b.l)[1].1).unwrap();
    assert_eq!(project["board"]["design_settings"]["rules"]["min_through_hole_diameter"], 0.2);
}

/// Thicker copper is etched less finely, and needs more around its holes and between its pads.
#[test]
fn thick_copper() {
    let finest = |b: &mut Bench, um: f64| {
        b.d.board.copper_um = um;
        (b.d.board.rules.track_mm, b.d.board.rules.clearance_mm) = (0.1, 0.1);
    };
    for (um, must) in [(35.0, 0.1), (70.0, 0.16), (87.5, 0.2), (122.5, 0.25), (157.5, 0.3)] {
        limit("F010", must, |b, gap| {
            finest(b, um);
            b.detour(S, G + 0.4 + gap);
            b.l.tracks.iter_mut().for_each(|t| t.width_mm = 0.4);
        });
        limit("F014", must, |b, width| {
            finest(b, um);
            b.l.tracks.iter_mut().for_each(|t| t.width_mm = if t.from.1 == S { width } else { 0.4 });
        });
    }
    limit("F014", 0.25, |b, ring| {
        b.d.board.copper_um = 70.0;
        b.extra(PadKind::Tht, (15.0, 25.0), (1.6, 1.6), Some((1.6 - 2.0 * ring, 1.6 - 2.0 * ring)));
    });
    for color in ["green", "black"] {
        limit("F018", 0.2, |b, web| {
            (b.d.board.copper_um, b.d.board.color) = (70.0, color.into());
            b.d.board.rules.clearance_mm = 0.16;
            b.extra(PadKind::Smd, (11.0 + web, G), (1.0, 1.0), None);
            b.cut(G);
            b.lay(G, Face::Top, &[(10.0, G), (10.0, 14.5), (14.0, 14.5), (14.0, G), (30.0, G)]);
        });
    }
    // KiCad hears of it too.
    let mut b = bench();
    finest(&mut b, 70.0);
    let files = nihilo_fab::kicad_project(&b.d, &b.l);
    let project: serde_json::Value = serde_json::from_slice(&files[1].1).unwrap();
    let rules = &project["board"]["design_settings"]["rules"];
    assert_eq!([&rules["min_clearance"], &rules["min_track_width"]], [0.16, 0.16]);
    assert!(String::from_utf8_lossy(&files[0].1).contains("(solder_mask_min_width 0.2)"));
}

/// A rule that nobody can keep is one cause, however many tracks keep to it.
#[test]
fn rules_that_nobody_can_keep() {
    type Case<'a> = (&'a str, &'a str, &'a dyn Fn(&mut Bench));
    let cases: [Case; 6] = [
        // Tracks and a neck in an area.
        ("F014", "`track 0.25mm`", &|b| {
            b.d.board.copper_um = 122.5;
            bridge(b, 0.22, 0.5);
        }),
        ("F010", "`clearance 0.25mm`", &|b| {
            b.d.board.copper_um = 122.5;
            b.l.tracks.iter_mut().for_each(|t| t.width_mm = 0.3);
            // Beside pads of two parts and beside each other.
            b.extra(PadKind::Smd, (15.0, V + 0.15 + 0.2 + 0.5), (1.0, 1.0), None);
            b.extra(PadKind::Smd, (17.0, G + 0.15 + 0.2 + 0.5), (1.0, 1.0), None);
            b.extra(PadKind::Smd, (19.0, S + 0.15 + 0.2 + 0.5), (1.0, 1.0), None);
        }),
        ("F014", "`via 0.3mm drill 0.2mm`", &|b| {
            b.d.board.thickness_mm = 2.0;
            (b.d.board.rules.via_mm, b.d.board.rules.via_drill_mm) = (0.25, 0.15);
            for y in [V, G, S, T] {
                let v = b.via(y, 20.0, y);
                (v.diameter_mm, v.drill_mm) = (0.25, 0.15);
            }
        }),
        ("F011", "`hole-clearance 0.2mm`", &|b| {
            b.d.board.rules.hole_clearance_mm = 0.1;
            b.extra(PadKind::Npth, (15.0, V + 0.1 + 0.1 + 0.5), (1.0, 1.0), Some((1.0, 1.0)));
            b.extra(PadKind::Npth, (17.0, G + 0.1 + 0.1 + 0.5), (1.0, 1.0), Some((1.0, 1.0)));
        }),
        ("F012", "`edge 0.2mm`", &|b| {
            b.d.board.rules.edge_mm = 0.1;
            b.detour(V, 0.2);
            b.detour(T, 29.8);
        }),
        ("F013", "`hole-to-hole 0.45mm`", &|b| {
            b.d.board.rules.hole_to_hole_mm = 0.3;
            for y in [V, G] {
                b.via(y, 18.0, y);
                b.via(y, 18.62, y);
            }
        }),
    ];
    for (code, words, make) in cases {
        let mut b = bench();
        make(&mut b);
        let found = b.is_wrong(code);
        assert!(found.help.as_ref().is_some_and(|h| h.contains(words) && h.contains("in `rules`")), "{found:?}");
        assert!(found.data["places"].as_array().unwrap().len() > 1, "{found:?}");
    }
    // What does not even keep to such a rule is told as ever.
    let mut b = bench();
    b.d.board.copper_um = 122.5;
    b.l.tracks.iter_mut().for_each(|t| t.width_mm = if t.from.1 == S { 0.15 } else { 0.3 });
    assert!(b.is_wrong("F014").help.as_ref().is_some_and(|h| h == "make it wider"));
}

/// Two fields of an area of ground with a bridge between them.
fn bridge(b: &mut Bench, width: f64, long: f64) {
    b.via(G, 12.0, G);
    b.via(G, 28.0, G);
    let (left, right) = (20.0 - long / 2.0, 20.0 + long / 2.0);
    let all = [
        rect(11.0, 12.0, left, 14.0),
        rect(left - 0.1, 13.0 - width / 2.0, right + 0.1, 13.0 + width / 2.0),
        rect(right, 12.0, 29.0, 14.0),
    ];
    b.pour(G, Face::Bottom, nihilo_geom::union(&all, &[]));
}

#[test]
fn necks_in_areas() {
    // Half of 0.004 mm on each side goes for the corners of round shapes.
    for (width, right) in [(0.2, true), (0.1962, true), (0.1958, false), (0.1, false), (0.02, false)] {
        for long in [0.05, 0.5, 5.0] {
            let mut b = bench();
            bridge(&mut b, width, long);
            // Without the track the area alone would join the pads.
            if right {
                b.is_right();
                continue;
            }
            let found = b.is_wrong("F014");
            assert!((found.data["is_mm"].as_f64().unwrap() - width).abs() < 1e-6, "{}", found.data);
            assert!((found.data["at"][0].as_f64().unwrap() - 20.0).abs() <= long / 2.0 + 0.1, "{}", found.data);
        }
    }
}

#[test]
fn necks_beside_pads() {
    // The round end of a track lies in the pad, or only its rim touches it.
    for (x, right) in [(10.4, true), (10.52, true), (10.56, false), (10.599, false)] {
        let mut b = bench();
        b.cut(S);
        b.lay(S, Face::Top, &[(x, S), (30.0, S)]);
        if right {
            b.is_right();
        } else {
            let found = b.is_wrong("F014");
            // A chord of the round end, where the edge of the pad cuts it.
            let chord = 2.0 * (0.1f64.powi(2) - (x - 10.5).powi(2)).sqrt();
            assert!((found.data["is_mm"].as_f64().unwrap() - chord).abs() < 0.01, "{chord}: {}", found.data);
            assert!(found.help.unwrap().contains("S is in pieces"));
        }
    }
    // Beyond that the net is in pieces.
    let mut b = bench();
    b.cut(S);
    b.lay(S, Face::Top, &[(10.61, S), (30.0, S)]);
    b.is_wrong("F015");
}

/// One that is no longer than a track is wide is only a corner of the area.
#[test]
fn an_area_that_ends_in_a_finger() {
    for (width, long, right) in [(0.2, 2.5, true), (0.19, 2.5, false), (0.06, 0.19, true), (0.06, 0.2, false), (0.06, 0.3, false)] {
        for (x, y) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)] {
            let mut b = bench();
            b.via(G, 20.0, 5.0);
            b.lay(G, Face::Bottom, &[(20.0, 5.0), (25.0, 10.0), (25.0, G)]);
            b.via(G, 25.0, G);
            // So far out of the middle of a field, and so far to the left.
            let at = |out: f64, left: f64| (20.0 + out * x - left * y, 5.0 + out * y + left * x);
            let (end, side) = (1.0 + long, width / 2.0);
            let finger = vec![at(0.9, -side), at(end, -side), at(end, side), at(0.9, side)];
            b.pour(G, Face::Bottom, nihilo_geom::union(&[rect(19.0, 4.0, 21.0, 6.0), finger.into()], &[]));
            if right {
                b.is_right();
                continue;
            }
            let found = b.is_wrong("F014");
            let (is, must) = (&found.data["at"], at(1.0 + long / 2.0, 0.0));
            let off = (is[0].as_f64().unwrap() - must.0).hypot(is[1].as_f64().unwrap() - must.1);
            assert!(off < 1e-6, "{width} x {long} towards {x}, {y}: {is}");
        }
    }
}

/// Beside a hole so small that nobody misses the copper around it, an area may be thin.
#[test]
fn pinholes_make_no_necks() {
    for (size, right) in [(0.05, true), (0.138, true), (0.139, false), (0.5, false)] {
        let mut b = bench();
        b.via(G, 20.0, G);
        let hole = rect(19.0, 14.95 - size, 19.0 + size, 14.95);
        b.pour(G, Face::Bottom, nihilo_geom::subtract(&[rect(18.0, 11.0, 22.0, 15.0)], &[hole]));
        if right {
            b.is_right();
        } else {
            assert!((b.is_wrong("F014").data["is_mm"].as_f64().unwrap() - 0.05).abs() < 1e-6);
        }
    }
    // A track and a via of one net brush against each other, with a slit between them that
    // ends where both leave another track.
    let mut b = bench();
    b.lay(G, Face::Top, &[(20.0, G), (20.0, G + 0.5)]);
    b.lay(G, Face::Top, &[(20.394, G), (20.394, G + 0.5)]);
    b.via(G, 20.394, G + 0.5);
    // Where round rims cross at a flat angle, corners instead of arcs tell.
    let found = b.is_wrong("F014");
    assert!((found.data["is_mm"].as_f64().unwrap() - 0.0894).abs() < 0.003, "{found:?}");
}

/// Two round ends touch each other and the edge of a pad around a pinhole. Each neck is
/// only the rim of the hole, but nothing else holds the net together.
#[test]
fn a_net_that_hangs_by_threads() {
    let mut b = bench();
    b.cut(S);
    b.lay(S, Face::Top, &[(10.63, S - 0.135), (29.0, S - 0.135), (30.0, S)]);
    b.lay(S, Face::Top, &[(10.63, S + 0.135), (11.0, S + 0.505)]);
    let n = b.l.tracks.len();
    b.l.tracks[n - 3..].iter_mut().for_each(|t| t.width_mm = 0.3);
    let found = b.is_wrong("F015");
    assert!(found.message.contains("hangs together only by copper narrower than 0.2 mm at (10."), "{}", found.message);
    let at = (found.data["at"][0].as_f64().unwrap(), found.data["at"][1].as_f64().unwrap());
    assert!((at.0 - 10.55).hypot(at.1 - S) < 0.2 && found.data["layer"] == "top", "{}", found.data);
}

#[test]
fn nets_in_pieces() {
    let mut b = bench();
    b.cut(S);
    let found = b.is_wrong("F015");
    assert!(found.subject.iter().any(|s| s == "a.P3") && found.subject.iter().any(|s| s == "b.P3"), "{:?}", found.subject);
    // From rim to rim: 20 mm less two halves of a pad.
    assert!((found.data["ways"][0]["mm"].as_f64().unwrap() - 19.0).abs() < 1e-6, "{}", found.data);
    // It goes down but not up again.
    b.lay(S, Face::Top, &[(10.0, S), (14.0, S)]);
    b.lay(S, Face::Bottom, &[(14.0, S), (26.0, S)]);
    b.lay(S, Face::Top, &[(26.0, S), (30.0, S)]);
    b.via(S, 14.0, S);
    b.is_wrong("F015");
    b.via(S, 26.0, S);
    b.is_right();
    // Copper of the net that hangs on nothing.
    b.lay(S, Face::Top, &[(18.0, 25.0), (22.0, 25.0)]);
    b.is_wrong("F015");
}

/// A pin with two pads that no copper joins: its name alone does not tell which is meant.
#[test]
fn pieces_with_pads_of_one_pin() {
    for (num, said) in
        [("9", "a.P3 and b.P3; pad 9 of a.P3"), ("3", "pad 3 of a.P3 at (10.00, 17.00) and b.P3; pad 3 of a.P3 at (5.00, 17.00)")]
    {
        let mut b = bench();
        let def = b.d.parts[0].def;
        let pin = b.d.defs[def].pins.iter_mut().find(|p| p.name == "P3").unwrap();
        pin.pads.push("9".into());
        b.comb(0).pads.push(pad(num, PadKind::Smd, (-5.0, 8.0), (1.0, 1.0), None));
        let found = b.is_wrong("F015");
        assert!(found.message.ends_with(said), "{}", found.message);
    }
}

#[test]
fn plated_holes_join_the_layers() {
    let mut b = bench();
    for part in 0..2 {
        let x = &mut b.comb(part).pads[2];
        (x.kind, x.shape, x.w, x.h, x.drill) = (PadKind::Tht, PadShape::Circle, 1.7, 1.7, Some((1.0, 1.0)));
    }
    b.cut(S);
    b.lay(S, Face::Bottom, &[(10.0, S), (30.0, S)]);
    b.is_right();
    // A pad on the surface is not reached from below.
    let x = &mut b.comb(1).pads[2];
    (x.kind, x.drill) = (PadKind::Smd, None);
    b.is_wrong("F015");
}

#[test]
fn what_the_layout_says_is_missing() {
    let mut b = bench();
    b.cut(S);
    let net = b.net(S);
    let missing = Unrouted::new(net, (10.0, S), (30.0, S));
    b.l.unrouted.push(missing.clone());
    let found = b.is_wrong("F002");
    assert!(found.message.contains("a.P3") && found.message.contains("b.P3"), "{}", found.message);
    assert!(found.help.iter().any(|h| h.contains("rules { track 0.15mm")), "{:?}", found.help);
    // Said of a net that is whole, and said of another than the one in pieces.
    let mut b = bench();
    b.l.unrouted.push(missing.clone());
    b.is_wrong("F003");
    b.cut(T);
    let mut codes = b.codes();
    codes.sort();
    assert_eq!(codes, ["F003", "F015"]);
}

#[test]
fn keepouts_of_footprints() {
    let area = (18.0, 14.0, 22.0, 16.0);
    border("F017", |b, over| {
        b.keepout(area, true, false, false);
        b.detour(S, 16.0 + 0.1 - over);
    });
    border("F017", |b, over| {
        b.keepout(area, false, false, true);
        b.pour(G, Face::Top, vec![rect(16.0, 12.5, 24.0, 14.0 + over)]);
    });
    border("F017", |b, over| {
        b.keepout(area, false, true, false);
        b.via(G, 22.0 + 0.3 - over, 15.0);
        b.lay(G, Face::Top, &[(23.5, G), (23.5, 15.0), (22.3 - over, 15.0)]);
    });
    // What it does not forbid may be there, and so may anything on the other side.
    let mut b = bench();
    b.keepout(area, false, true, true);
    b.detour(S, 15.0);
    b.is_right();
    let mut b = bench();
    b.keepout((18.0, 14.0, 22.0, 18.0), true, false, true);
    b.cut(S);
    b.lay(S, Face::Top, &[(10.0, S), (14.0, S)]);
    b.lay(S, Face::Bottom, &[(14.0, S), (26.0, S)]);
    b.lay(S, Face::Top, &[(26.0, S), (30.0, S)]);
    b.via(S, 14.0, S);
    b.via(S, 26.0, S);
    b.is_right();
}

#[test]
fn a_track_may_leave_a_pad_in_a_keepout() {
    // The keep-out covers pad 3 of the left comb and reaches 0.3 mm beyond it.
    let covers = |b: &mut Bench| b.keepout((9.2, S - 0.8, 10.8, S + 0.8), true, true, true);
    let mut b = bench();
    covers(&mut b);
    b.is_right();
    // Its net may not go on through the keep-out where it is wider.
    let mut b = bench();
    b.keepout((9.2, S - 0.8, 13.0, S + 0.8), true, true, true);
    b.is_wrong("F017");
    // Nor may another net pass, however far it keeps from the pad.
    let mut b = bench();
    b.keepout((9.2, S - 0.8, 10.8, S + 2.0), true, true, true);
    b.cut(T);
    b.lay(T, Face::Top, &[(10.0, T), (12.0, T), (12.0, S + 1.8), (8.0, S + 1.8)]);
    b.lay(T, Face::Top, &[(12.0, T), (30.0, T)]);
    assert!(b.is_wrong("F017").subject.contains(&"T".to_string()));
}

#[test]
fn room_for_the_heads_of_screws() {
    // A head of 5 mm at (20, 25): its rim is at 22.5.
    border("F017", |b, over| {
        b.screw(20.0, 25.0);
        b.detour(T, 22.5 - 0.1 + over);
    });
    border("F017", |b, over| {
        b.screw(20.0, 25.0);
        b.via(T, 20.0, 22.5 - 0.3 + over);
        b.lay(T, Face::Top, &[(20.0, T), (20.0, 22.0)]);
    });
    for layer in Face::ALL {
        border("F017", |b, over| {
            b.screw(20.0, 25.0);
            b.via(T, 28.0, T);
            b.pour(T, layer, vec![rect(16.0, 20.0, 28.5, 22.5 + over)]);
        });
    }
}

/// Whoever solders a pad with a hole needs the heat that solid copper would take away.
#[test]
fn gaps_around_pads_with_holes() {
    // The middle of the gap is a circle of 1.8 mm. Six times 0.4 mm of it may be covered,
    // by four spokes 0.6 mm each: these are chords of 0.589 mm.
    let chord = 1.8 * (0.6f64 / 1.8).sin();
    let board = |spoke: f64, gap: f64| {
        let mut b = bench();
        let hole = Some((0.9, 0.9));
        b.comb(0).pads.push(pad("2", PadKind::Tht, (10.0, G - V), (1.6, 1.6), hole));
        let ring = Polygon::from(Shape::disc((20.0, G), 1.6 + 2.0 * gap).polygon(1e-4));
        let free = nihilo_geom::subtract(&[rect(17.0, 10.0, 23.0, 16.0)], &[ring]);
        let half = spoke / 2.0;
        let cross = [rect(18.0, G - half, 22.0, G + half), rect(20.0 - half, G - 2.0, 20.0 + half, G + 2.0)];
        b.pour(G, Face::Bottom, nihilo_geom::union(&free, &cross));
        b
    };
    for (spoke, gap) in [(0.4, 0.2), (chord - 0.001, 0.2)] {
        board(spoke, gap).is_right();
    }
    // Spokes too wide, no gap, and hardly one. Corners stand for the circle.
    for (spoke, gap) in [(chord + 0.001, 0.2), (4.0, 0.2), (0.4, 0.05)] {
        let found = board(spoke, gap).is_wrong("F017");
        assert!((found.data["must_mm"].as_f64().unwrap() - (1.8 * std::f64::consts::PI - 2.4)).abs() < 0.005, "{found:?}");
        assert!(found.message.starts_with("the gap between pad 2 of a.P2 and the area of G is open along only"), "{}", found.message);
    }
}

#[test]
fn webs_of_solder_mask() {
    for (color, must) in [("green", 0.1), ("blue", 0.1), ("white", 0.13), ("black", 0.13)] {
        // Openings are larger than their pads by 0.03 mm on each side.
        limit("F018", must, |b, web| {
            b.d.board.color = color.into();
            (b.d.board.rules.clearance_mm, b.d.board.rules.mask_margin_mm) = (0.1, 0.03);
            b.extra(PadKind::Smd, (11.0 + 2.0 * 0.03 + web, G), (1.0, 1.0), None);
            b.cut(G);
            b.lay(G, Face::Top, &[(10.0, G), (10.0, 14.5), (14.0, 14.5), (14.0, G), (30.0, G)]);
        });
    }
    // Solder must not run into the hole of a via beside its pad.
    limit("F018", 0.1, |b, web| {
        b.via(S, 10.5 + web + 0.15, S);
    });
    let mut b = bench();
    b.via(S, 10.2, S);
    assert!(b.is_wrong("F018").message.contains("opens into pad a.P3"));
    // Between pads of one net there is nothing to bridge.
    let mut b = bench();
    b.d.board.rules.mask_margin_mm = 0.06;
    b.comb(0).pads.push(pad("2", PadKind::Smd, (1.05, 4.0), (1.0, 1.0), None));
    b.is_right();
}

/// The tab of a transistor through which much flows takes narrow vias, also where its paste is printed: some
/// packages draw each window as a small pad of its own on the large one.
#[test]
fn vias_in_a_tab_with_windows() {
    let tab = |amps: Option<f64>, drill_mm: f64| {
        let mut b = bench();
        // The last pad: all others lie on one side of it, or it would be one that leads heat away.
        let t = b.net(T);
        b.d.nets[t].class.amps = amps;
        let pads = &mut b.comb(0).pads;
        (pads[3].w, pads[3].h, pads[3].paste) = (2.4, 2.4, false);
        pads.extend([-0.6, 0.6].map(|x| pad("4", PadKind::Smd, (x, 12.0), (0.9, 1.0), None)));
        b.via(T, 10.6, T).drill_mm = drill_mm;
        b
    };
    tab(Some(10.0), 0.3).is_right();
    // Through a wide hole the solder runs away, and what carries little needs none there.
    for b in [tab(Some(10.0), 0.4), tab(None, 0.3)] {
        assert!(b.found().0.iter().any(|f| f.code == "F018" && f.message.contains("opens into pad 4 of a.P4")));
    }
}

#[test]
fn copper_beside_openings() {
    // The mask opens 0.12 mm beyond the pad, and copper of others has to stay below it.
    limit("F018", 0.09, |b, gap| {
        b.d.board.rules.mask_margin_mm = 0.12;
        b.extra(PadKind::Smd, (20.0, 15.0), (1.0, 1.0), None);
        b.detour(S, 15.0 + 0.5 + 0.12 + 0.1 + gap);
    });
}

#[test]
fn lines_and_letters() {
    let line = |width_mm: f64| SilkLine { from: (2.0, 2.0), to: (4.0, 2.0), width_mm };
    limit("F019", 0.15, |b, width| b.comb(0).silk.push(line(width)));
    let text = |text: &str, x_mm: f64, y_mm: f64| SilkText { text: text.into(), face: Face::Top, x_mm, y_mm, rot_deg: 0.0 };
    limit("F019", 1.0, |b, high| {
        b.d.board.rules.silk_text_mm = high;
        b.l.texts.push(text("OK", 20.0, 15.0));
    });
    limit("F019", 0.15, |b, wide| {
        b.d.board.rules.silk_width_mm = wide;
        b.l.texts.push(text("OK", 20.0, 15.0));
    });
    // One text above the other.
    let mut b = bench();
    b.l.texts = vec![text("ONE", 20.0, 15.0), text("TWO", 20.0, 11.0)];
    b.is_right();
    b.l.texts[1].y_mm = 15.3;
    b.is_wrong("F019");
    // On the other side it is in nobody's way.
    b.l.texts[1].face = Face::Bottom;
    b.is_right();
    // Across a line of a part.
    let mut b = bench();
    b.comb(0).silk.push(line(0.15));
    b.l.texts.push(text("ONE", 13.0, 11.0));
    b.is_wrong("F019");
}

/// Over a slot in the board and beyond a corner that is missing there is nothing to print on: a
/// word that lies there whole is as lost as one that is cut.
#[test]
fn words_over_nothing() {
    let slot = Cutout { x_mm: 20.0, y_mm: 25.0, w_mm: 12.0, h_mm: 4.0, corner_mm: 0.5, rot_deg: 0.0 };
    let corner = |x_mm: f64, y_mm: f64| Corner { x_mm, y_mm, r_mm: 0.0 };
    // 40 x 30 mm, and the upper left corner of 8 x 8 mm is not there.
    let angle = vec![corner(0.0, 0.0), corner(40.0, 0.0), corner(40.0, 30.0), corner(8.0, 30.0), corner(8.0, 22.0), corner(0.0, 22.0)];
    for (outline, cutouts, at, right) in [
        (vec![], vec![slot], (20.0, 25.0), false),
        (vec![], vec![slot], (13.0, 25.0), false),
        (vec![], vec![slot], (31.0, 25.0), true),
        (angle.clone(), vec![], (4.0, 26.0), false),
        (angle.clone(), vec![], (8.0, 26.0), false),
        (angle, vec![], (20.0, 26.0), true),
    ] {
        let mut b = bench();
        (b.d.board.outline, b.d.board.cutouts) = (outline, cutouts);
        b.is_right();
        b.l.texts.push(SilkText { text: "OK".into(), face: Face::Top, x_mm: at.0, y_mm: at.1, rot_deg: 0.0 });
        if right { b.is_right() } else { drop(b.is_wrong("F019")) }
    }
}

/// Where the ink of a text ends.
fn ink(b: &Bench, t: &SilkText) -> nihilo_geom::Rect {
    let all = letters(t, &b.d.board.rules);
    let width = b.d.board.rules.silk_width_mm;
    nihilo_geom::Rect::around(all.iter().map(|(p, q)| Shape::stroke(*p, *q, width).bounds()).flat_map(|r| [r.min, r.max])).unwrap()
}

#[test]
fn letters_that_are_cut() {
    // The left stroke of an E stands beside a pad, then beside the edge of the board.
    for (at, rim, turn) in [((11.4, G + 2.0), 10.5, 0.0), ((39.0, 25.0), 40.0, 180.0)] {
        for (gap, right) in [(0.16, true), (0.1501, true), (0.149, false), (0.0, false), (-0.2, false)] {
            let mut b = bench();
            b.extra(PadKind::Smd, (10.0, G + 2.0), (1.0, 2.0), None);
            let mut t = SilkText { text: "E".into(), face: Face::Top, x_mm: at.0, y_mm: at.1, rot_deg: turn };
            let ink = ink(&b, &t);
            t.x_mm += if turn == 0.0 { rim + gap - ink.min.0 } else { rim - gap - ink.max.0 };
            b.l.texts.push(t);
            if right { b.is_right() } else { drop(b.is_wrong("F019")) }
        }
    }
}

#[test]
fn the_dot_beside_pin_1() {
    limit("F019", 0.15, |b, gap| b.comb(0).pin1_mark = Some((-0.5 - gap - PIN1_DOT_MM / 2.0, 0.0)));
    // Beside an unplated hole of somebody else, whose opening is 0.1 mm wider.
    limit("F019", 0.15, |b, gap| {
        b.comb(1).pads.push(pad("9", PadKind::Npth, (-10.0, 16.0), (1.0, 1.0), Some((1.0, 1.0))));
        b.comb(0).pin1_mark = Some((10.0 - 0.6 - gap - PIN1_DOT_MM / 2.0, 16.0));
    });
    limit("F019", 0.15, |b, gap| b.comb(0).pin1_mark = Some((10.0, 21.0 - gap - PIN1_DOT_MM / 2.0)));
}

#[test]
fn the_dot_and_via_holes() {
    // A single via landing right on the nominal pin-1 dot moves the dot to a nearby clear
    // place beside pin 1 (still clear of every via hole and pad by >= 0.15 mm), and passes DRC.
    let mut b = bench();
    b.comb(0).pin1_mark = Some((-1.5, 0.0));
    let at = b.l.placements[0].apply((-1.5, 0.0));
    b.lay(V, Face::Top, &[(10.0, V), at]);
    b.via(V, at.0, at.1);
    let moved = nihilo_geom::surface::ink(&b.d, &b.l, Face::Top)
        .into_iter()
        .find(|i| matches!(i.mark, nihilo_geom::surface::Mark::Pin1(0)))
        .expect("pin-1 dot must not vanish");
    let dist = (moved.from.0 - at.0).hypot(moved.from.1 - at.1);
    assert!(dist >= PIN1_DOT_MM / 2.0 + 0.15 + 0.15 - 1e-6, "dot still overlaps via hole: dist={dist:.4} mm, at={:?}", moved.from);
    b.is_right();

    // When vias surround every reachable spot beside pin 1, the dot must NOT vanish;
    // DRC must report F019 naming the via hole.
    let mut crowded = bench();
    crowded.comb(0).pin1_mark = Some((-1.5, 0.0));
    let center = crowded.l.placements[0].apply((-1.5, 0.0));
    for ix in -3..=3 {
        for iy in -3..=3 {
            let (vx, vy) = (center.0 + ix as f64 * 0.65, center.1 + iy as f64 * 0.65);
            if vx < 9.2 && vy.abs() < 25.0 {
                crowded.l.vias.push(Via { net: crowded.d.ground, x_mm: vx, y_mm: vy, drill_mm: 0.3, diameter_mm: 0.6 });
            }
        }
    }
    let kept = nihilo_geom::surface::ink(&crowded.d, &crowded.l, Face::Top)
        .into_iter()
        .find(|i| matches!(i.mark, nihilo_geom::surface::Mark::Pin1(0)));
    assert!(kept.is_some(), "blocked pin-1 dot must not vanish");
    let diags = nihilo_fab::drc(&crowded.d, &crowded.l);
    let dot_err = diags.0.iter().find(|d| d.code == "F019" && d.message.contains("pin 1") && d.message.contains("via"));
    assert!(dot_err.is_some(), "expected F019 pin-1 dot vs via error, got: {diags:?}");
}

#[test]
fn parts_and_wishes() {
    // The courtyards of the combs reach 1 mm to each side.
    for (x, right) in [(12.001, true), (11.99, false)] {
        let mut b = bench();
        b.l.tracks.clear();
        b.d.parts.iter_mut().take(2).for_each(|part| part.pins.fill(None));
        b.l.placements[1].x_mm = x;
        if right { b.is_right() } else { drop(b.is_wrong("F020")) }
    }
    let wish = |hint: PlacementHint| {
        let mut b = bench();
        b.d.parts[1].hints.push(hint);
        b
    };
    let at = |x_mm: f64| PlacementHint::At { x_mm, y_mm: V, rot_deg: 0.0 };
    wish(at(30.0)).is_right();
    assert!((wish(at(30.01)).is_wrong("F021").data["misses_by_mm"].as_f64().unwrap() - 0.01).abs() < 1e-9);
    // 18 mm lie between the courtyards.
    let near = |within_mm: f64| PlacementHint::Near { part: 0, pin: None, within_mm };
    let away = |at_least_mm: f64| PlacementHint::Away { part: 0, at_least_mm };
    wish(near(18.0)).is_right();
    wish(near(17.99)).is_wrong("F021");
    wish(away(18.0)).is_right();
    wish(away(18.01)).is_wrong("F021");
    wish(PlacementHint::Edge { side: Side::Right, at_mm: None }).is_wrong("F021");
}

/// Bodies, windows, the edge and the heads of screws. KiCad knows only the last.
#[test]
fn parts_in_each_others_way() {
    let judge = |b: &Bench, wrong: Option<&str>| match wrong {
        Some(what) => assert!(b.is_wrong("F020").message.contains(what)),
        None => b.is_right(),
    };
    // A shelf that the right comb holds over the left one: from `x` on, `z` above the board.
    let shelf = |x: f64, z: f64| {
        let mut b = bench();
        let body = b.comb(1).body.as_mut().unwrap();
        (body.size_mm, body.offset_mm) = ((30.0 - x, 2.0, 1.0), ((x - 30.0) / 2.0, 6.0, z));
        b
    };
    // The body of the left comb is 1 mm wide and high, and wants 0.3 mm of air: above it,
    // and beside it from what is not above it.
    let run = Some("run into each other above the board");
    for (x, z, wrong) in [(5.0, 1.3, None), (5.0, 1.29, run), (10.51, 1.1, None), (10.49, 1.1, run), (10.81, 0.5, None), (10.79, 0.5, run)]
    {
        judge(&shelf(x, z), wrong);
    }
    // Nothing may be above a window.
    for (x, wrong) in [(10.51, None), (10.49, Some("needs an opening in the lid"))] {
        let mut b = shelf(x, 2.0);
        let window = Opening { kind: OpeningKind::Window, at_mm: (0.0, 6.0, 1.0), size_mm: (1.0, 1.0), plugged_mm: None };
        b.comb(0).body.as_mut().unwrap().openings.push(window);
        judge(&b, wrong);
    }
    // The courtyard, which reaches 1 mm to the left, ends 0.25 mm before the edge.
    for (x, wrong) in [(1.25, None), (1.24, Some("does not fit inside the edge"))] {
        let mut b = bench();
        b.l.placements[0].x_mm = x;
        b.l.tracks.iter_mut().for_each(|t| t.from.0 = x);
        judge(&b, wrong);
    }
    for (x, wrong) in [(6.5, None), (6.51, Some("in the way of a screw"))] {
        let mut b = bench();
        b.screw(x, 15.0);
        judge(&b, wrong);
    }
}

/// The left comb becomes a socket whose mouth lies 1 mm to the left of its pads.
#[test]
fn sockets_reach_through_the_edge() {
    let socket = |x: f64| {
        let mut b = bench();
        at_the_left_edge(&mut b, x);
        b
    };
    for (x, inside) in [(1.0, None), (1.2, None), (1.21, Some("ends 0.21 mm inside")), (10.0, Some("ends 9 mm inside"))] {
        let b = socket(x);
        match inside {
            Some(what) => assert!(b.is_wrong("F021").message.contains(what)),
            None => b.is_right(),
        }
    }
    // Turned away from the edge.
    let mut b = socket(2.5);
    let turned = Placement { rot_deg: 3.0, ..b.l.placements[0] };
    put_the_socket(&mut b, turned);
    let found = b.is_wrong("F021");
    assert!(found.message.contains("but faces none"), "{}", found.message);
    // A wish for this edge that is not kept says the same, and says it alone.
    let mut b = socket(10.0);
    b.d.parts[0].hints.push(PlacementHint::Edge { side: Side::Left, at_mm: None });
    assert!(b.is_wrong("F021").message.contains("misses its place by 9 mm: edge left"));
}

#[test]
fn sides_of_the_board() {
    // Whoever is below without a wish, and whoever is above in spite of one.
    let mut b = bench();
    b.l.tracks.iter_mut().for_each(|t| t.layer = Copper(1));
    b.l.placements.iter_mut().for_each(|p| p.face = Face::Bottom);
    assert_eq!(b.codes(), ["F021", "F021"]);
    b.d.parts.iter_mut().for_each(|p| p.hints.push(PlacementHint::Bottom));
    b.is_right();
    b.l.tracks.iter_mut().for_each(|t| t.layer = Copper(0));
    b.l.placements.iter_mut().for_each(|p| p.face = Face::Top);
    assert_eq!(b.codes(), ["F021", "F021"]);
}

#[test]
fn texts_of_the_source() {
    let mut b = bench();
    b.d.board.texts.push(BoardText { text: "HI".into(), place: TextPlace::At { x_mm: 20.0, y_mm: 15.0, rot_deg: 90.0 } });
    b.is_wrong("F021");
    let text = |x_mm: f64, y_mm: f64, rot_deg: f64| SilkText { text: "HI".into(), face: Face::Top, x_mm, y_mm, rot_deg };
    for (t, right) in
        [(text(20.0, 15.0, 90.0), true), (text(20.0, 15.0, -270.0), true), (text(20.01, 15.0, 90.0), false), (text(20.0, 15.0, 0.0), false)]
    {
        b.l.texts = vec![t];
        if right { b.is_right() } else { drop(b.is_wrong("F021")) }
    }
    // Beside a pin: closer to its pad than to those of its neighbours.
    b.d.board.texts[0].place = TextPlace::Near { part: 0, pin: Some(2) };
    for (y, right) in [(S - 1.5, true), (G + 1.5, false)] {
        b.l.texts = vec![text(8.0, y, 0.0)];
        if right { b.is_right() } else { drop(b.is_wrong("F021")) }
    }
}

/// A text beside a part is on the side of the part, and what is missing says what helps.
#[test]
fn texts_beside_parts_are_on_their_side() {
    let mut b = bench();
    b.d.board.texts.push(BoardText { text: "HI".into(), place: TextPlace::Near { part: 0, pin: Some(2) } });
    let missing = b.is_wrong("F021");
    assert!(missing.message.contains("on the component side") && missing.help.unwrap().contains("text .. near"));
    b.l.texts = vec![SilkText { text: "HI".into(), face: Face::Bottom, x_mm: 8.0, y_mm: S - 1.5, rot_deg: 0.0 }];
    b.is_wrong("F021");
    b.l.placements[0].face = Face::Bottom;
    let said = |b: &Bench| nihilo_fab::drc(&b.d, &b.l).0.iter().any(|x| x.message.contains("\"HI\""));
    assert!(!said(&b));
    b.l.texts[0].face = Face::Top;
    assert!(said(&b));
}

/// Whoever solders a part by hand finds its place by what is printed there.
#[test]
fn parts_soldered_by_hand_are_named() {
    let mut b = bench();
    b.d.parts[0].source.by_hand = true;
    let name = b.d.parts[0].refdes.clone();
    let found = b.is_wrong("F021");
    assert!(found.message.contains(&name) && found.severity == Severity::Note);
    let text = |layer| SilkText { text: name.clone(), face: layer, x_mm: 8.0, y_mm: S - 1.5, rot_deg: 0.0 };
    b.l.texts = vec![text(Face::Top)];
    b.is_right();
    b.l.texts = vec![text(Face::Bottom)];
    b.is_wrong("F021");
}

#[test]
fn a_wrong_claim_is_told_as_such() {
    let mut b = bench();
    let (s, t) = (b.net(S), b.net(T));
    // The whole track of S says it belongs to T.
    b.l.tracks.iter_mut().filter(|x| x.net == s).for_each(|x| x.net = t);
    let found = b.is_wrong("F003");
    assert!(found.message.contains('S') && found.message.contains('T'), "{}", found.message);
    // A track that really joins two nets is a short, whatever it says.
    let mut b = bench();
    b.lay(S, Face::Top, &[(20.0, S), (20.0, T)]);
    b.is_wrong("F016");
}

#[test]
fn distances_at_odd_angles_and_from_below() {
    for (layer, rot_deg) in [(Face::Top, 30.0), (Face::Top, 217.0), (Face::Bottom, 37.0), (Face::Bottom, -71.3)] {
        limit("F010", 0.2, |b, gap| {
            // The right comb has no nets and stands alone. A track runs along its pads.
            b.l.tracks.clear();
            b.d.parts[1].pins.fill(None);
            if layer == Face::Bottom {
                b.d.parts[1].hints.push(PlacementHint::Bottom);
            }
            let comb = Placement { part: 1, x_mm: 25.0, y_mm: 15.0, rot_deg, face: layer };
            for pad in &mut b.comb(1).pads {
                pad.y -= 6.0;
            }
            b.comb(1).courtyard = RectMm { x0: -1.0, y0: -7.0, x1: 1.0, y1: 7.0 };
            b.l.placements[1] = comb;
            let beside = -(0.5 + gap + 0.1);
            let mut ends = [comb.apply((beside, -7.0)), comb.apply((beside, 7.0))];
            ends.sort_by(|p, q| p.0.total_cmp(&q.0));
            b.lay(S, Face::Top, &[(10.0, S), (13.0, S)]);
            b.via(S, 13.0, S);
            b.lay(S, layer, &[(13.0, S), ends[0], ends[1]]);
        });
    }
}
