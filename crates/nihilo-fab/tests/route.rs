//! The router and the areas of ground, judged by a search over all pairs and,
//! where it is installed, by KiCad.

#[path = "route/audit.rs"]
mod audit;
#[path = "route/boards.rs"]
mod boards;
#[path = "route/paper.rs"]
mod paper;

use boards::{Turns, Wanted, generated, placed, sentinel, tangled};
use nihilo_fab::{drc, route};
use nihilo_geom::{Shape, grow, subtract};
use nihilo_ir::{BoardHole, Design, Face, Layout, NetKind, PadKind, Placement, Severity, Track, Unrouted, Via};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Seconds that this thread was computing: the clock on the wall also counts
/// what others do on the machine.
fn busy() -> f64 {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    text.split(' ').next().and_then(|ns| ns.parse::<f64>().ok()).unwrap_or(0.0) / 1e9
}

/// Where a run leaves its boards for whoever wants to look at them.
fn out() -> Option<PathBuf> {
    std::env::var_os("ROUTE_OUT").map(PathBuf::from)
}

fn keep(name: &str, d: &Design, l: &Layout) {
    if let Some(dir) = out() {
        std::fs::write(dir.join(format!("{name}.json")), paper::numbers(d, l).to_string()).unwrap();
    }
}

/// Routes a board and lets nothing pass that is wrong with it. What is missing
/// is told in `unrouted`; the audit compares that with the copper.
fn routed(name: &str, d: &Design, p: Vec<Placement>, seed: u64) -> Layout {
    let l = route(d, p, seed);
    keep(name, d, &l);
    let found = audit::audit(d, &l);
    assert!(found.is_empty(), "{name}: {found:#?}");
    l
}

/// An empty directory of a test's own.
fn fresh(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Lets KiCad check the boards in a directory, if it is there.
fn ask_kicad(dir: &Path) {
    for (name, found) in paper::kicad(dir).into_iter().flatten() {
        assert!(found.is_empty(), "KiCad on {name}: {found:#?}");
    }
}

#[test]
fn the_sample_is_complete_wherever_its_parts_are() {
    let (d, dir) = (sentinel(), fresh("route-sample"));
    let mut arrangements = (1..20).filter_map(|seed| Some((seed, placed(&d, seed, Turns::Quarter, 200_000)?)));
    for _ in 0..3 {
        let (seed, p) = arrangements.next().expect("the search finds three of them");
        let name = format!("sample{seed}");
        let l = routed(&name, &d, p, seed);
        let q = audit::quality(&d, &l);
        assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
        // The ground below is one large piece, no wire wanders, supplies are wide.
        assert!(q.plane > 0.8 && q.track_mm < 1.5 * q.least_mm && q.narrow_mm < 3.0, "{q:?}");
        assert!(q.vias < 30 && (40..120).contains(&q.ground_vias), "{q:?}");
        std::fs::write(dir.join(format!("{name}.json")), paper::numbers(&d, &l).to_string()).unwrap();
    }
    ask_kicad(&dir);
}

/// Of every kind one: parts below, turned by 45 degrees or anyhow, a long narrow
/// board, a crowded one.
#[test]
fn small_boards_are_complete() {
    let dir = fresh("route-small");
    let boards = [
        Wanted { seed: 27, fill: 0.45, aspect: 1.0, below: 0.0, turns: Turns::Quarter },
        Wanted { seed: 141, fill: 0.40, aspect: 5.0, below: 0.7, turns: Turns::Eighth },
        Wanted { seed: 148, fill: 0.45, aspect: 1.4, below: 0.3, turns: Turns::Any },
        // Complete only the second time.
        wanted(52),
    ];
    for w in boards {
        let (d, p) = grown(w);
        let l = routed(&format!("small{}", w.seed), &d, p, w.seed);
        assert!(l.unrouted.is_empty(), "{w:?}: {:?}", l.unrouted);
        std::fs::write(dir.join(format!("small{}.json", w.seed)), paper::numbers(&d, &l).to_string()).unwrap();
    }
    ask_kicad(&dir);
}

/// Four layers and six: ground inside in one piece, an area for every supply.
#[test]
fn more_layers() {
    let dir = fresh("route-layers");
    let boards = [
        (4, Wanted { seed: 27, fill: 0.45, aspect: 1.0, below: 0.3, turns: Turns::Quarter }),
        (4, Wanted { seed: 148, fill: 0.45, aspect: 1.4, below: 0.3, turns: Turns::Any }),
        (6, Wanted { seed: 141, fill: 0.40, aspect: 5.0, below: 0.7, turns: Turns::Eighth }),
        // Vias of the ground beside a pad with a hole; passages between two supplies.
        (4, wanted(53)),
        (4, wanted(311)),
    ];
    for (layers, w) in boards {
        let (mut d, p) = grown(w);
        d.board.layers = layers;
        let name = format!("layers{layers}-{}", w.seed);
        let l = routed(&name, &d, p, w.seed);
        assert!(l.unrouted.is_empty(), "{name}: {:?}", l.unrouted);
        let found: Vec<_> = drc(&d, &l).0.into_iter().filter(|x| x.severity == Severity::Error).map(|x| x.message).collect();
        assert!(found.is_empty(), "{name}: {found:#?}");
        let on = |layer: u8| l.pours.iter().filter(move |p| p.layer.0 == layer);
        let (ground, supplies) = (1, if layers == 4 { 2 } else { 3 });
        assert!(on(ground).all(|p| p.net == d.ground && p.polygons.len() == 1) && on(ground).count() == 1, "{name}");
        let inside: Vec<_> = l.tracks.iter().filter(|t| t.layer.0 == ground).map(|t| (&d.nets[t.net].name, t)).collect();
        assert!(inside.is_empty(), "{name}: tracks part the ground: {inside:?}");
        // A supply of one pad has nothing to be joined with.
        let pads = |net| {
            l.placements
                .iter()
                .flat_map(|p| d.footprint(p.part).pads.iter().map(|x| d.pad_net(p.part, x)))
                .filter(|n| *n == Some(net))
                .count()
        };
        let powers = (0..d.nets.len()).filter(|n| d.nets[*n].kind == NetKind::Power && pads(*n) > 1);
        assert!(powers.clone().count() > 1);
        for net in powers {
            assert!(on(supplies).any(|p| p.net == net), "{name}: no area of {}", d.nets[net].name);
        }
        std::fs::write(dir.join(format!("{name}.json")), paper::numbers(&d, &l).to_string()).unwrap();
    }
    ask_kicad(&dir);
}

/// Faults planted in a good board: the audit is worth nothing if it misses them.
#[test]
fn the_audit_finds_planted_faults() {
    let (d, p) = grown(Wanted { seed: 44, fill: 0.35, aspect: 1.0, below: 0.3, turns: Turns::Quarter });
    let good = routed("good", &d, p, 1);
    let long = |t: &Track| (t.to.0 - t.from.0).hypot(t.to.1 - t.from.1);
    let i = (0..good.tracks.len())
        .filter(|i| good.tracks[*i].net != d.ground)
        .max_by(|a, b| long(&good.tracks[*a]).total_cmp(&long(&good.tracks[*b])));
    let (i, ground) = (i.unwrap(), good.vias.iter().position(|v| v.net == d.ground).unwrap());
    let t = good.tracks[i];
    let aside = |p: (f64, f64), by: f64| (p.0 - by * (t.to.1 - t.from.1) / long(&t), p.1 + by * (t.to.0 - t.from.0) / long(&t));
    let on = |k: f64| (t.from.0 + k * (t.to.0 - t.from.0), t.from.1 + k * (t.to.1 - t.from.1));
    let (middle, track) = (on(0.5), |from, to| Track { from, to, ..t });
    // A place in the middle of the pour, and what is cut out around it.
    let wide = grow(&good.pours[1].polygons, -1.0)[0].outer[0];
    let hole = |x: f64, width: f64| Shape::rect((wide.0 + x, wide.1), (width, 0.6), 0.0, 0.0).polygon(0.001).into();
    let sensor = good.placements.iter().find(|p| d.footprint(p.part).keepouts.iter().any(|k| k.tracks)).unwrap();
    let (pad, from, _) = sensor.pads(d.footprint(sensor.part)).next().unwrap();
    let (net, to) = (d.pad_net(sensor.part, pad).unwrap(), sensor.apply((0.0, pad.y)));
    type Fault<'a> = (&'a str, Box<dyn Fn(&mut Layout) + 'a>);
    let faults: [Fault; 14] = [
        ("keep-out", Box::new(|l| l.tracks.push(Track { net, layer: d.board.copper(sensor.face), from, to, ..t }))),
        ("a hair of a gap", Box::new(|l| l.pours[1].polygons = subtract(&l.pours[1].polygons, &[hole(0.0, 0.03)]))),
        ("a thread of copper", Box::new(|l| l.pours[1].polygons = subtract(&l.pours[1].polygons, &[hole(-0.3, 0.41), hole(0.3, 0.41)]))),
        ("connections are said to be missing", Box::new(|l| l.tracks.retain(|x| *x != t))),
        ("ends in nothing", Box::new(|l| l.tracks.push(track(middle, aside(middle, 0.4))))),
        ("wide", Box::new(|l| l.tracks[i].width_mm = d.board.rules.track_mm - 0.01)),
        ("odd angle", Box::new(|l| l.tracks[i].to = aside(t.to, 0.1))),
        ("sharp angle", Box::new(|l| l.tracks.push(track(middle, aside(on(0.7), 0.2 * long(&t)))))),
        (
            "circle",
            Box::new(|l| {
                l.tracks.extend(
                    [(t.from, aside(t.from, 0.3)), (aside(t.from, 0.3), aside(t.to, 0.3)), (aside(t.to, 0.3), t.to)]
                        .map(|(a, b)| track(a, b)),
                )
            }),
        ),
        ("clearance", Box::new(|l| l.vias[ground].net = t.net)),
        ("holes", Box::new(|l| l.vias.push(Via { x_mm: l.vias[ground].x_mm + 0.4, ..l.vias[ground] }))),
        ("too close to the edge", Box::new(|l| l.vias[ground].x_mm = 0.4)),
        ("too thin", Box::new(|l| l.pours[0].polygons.push(vec![(0.0, 0.0), (0.1, 0.0), (0.1, 1.0), (0.0, 1.0)].into()))),
        ("connected to nothing", Box::new(|l| l.pours[0].polygons.push(vec![(-3.0, 0.0), (-1.0, 0.0), (-1.0, 2.0), (-3.0, 2.0)].into()))),
    ];
    for (word, plant) in faults {
        let mut bad = good.clone();
        plant(&mut bad);
        let found = audit::audit(&d, &bad);
        assert!(found.iter().any(|f| f.contains(word)), "{word}: {found:#?}");
    }
}

/// Connections that the pads of a design need.
fn needed(d: &Design) -> usize {
    let pads = |part: usize| d.footprint(part).pads.iter().filter_map(move |pad| d.pad_net(part, pad));
    let mut count = vec![0usize; d.nets.len()];
    d.real_parts().flat_map(|(part, _)| pads(part)).for_each(|net| count[net] += 1);
    count.iter().map(|n| n.saturating_sub(1)).sum()
}

/// A wall of screws parts the board: what lies on one side is connected, and
/// the rest is told instead of drawn.
#[test]
fn what_cannot_be_connected_is_told() {
    let mut d = few();
    let screw = |i: i32| BoardHole { x_mm: 9.0, y_mm: 3.0 * f64::from(i), thread_mm: 2.0, drill_mm: 2.2, keepout_mm: 4.5 };
    d.board.holes.extend((0..=6).map(screw));
    // The header stands alone on the left; each of its four pins is needed on the right.
    let header = d.part_by_path("j").unwrap();
    let mut p = at(&d, |i| (13.0 + 3.0 * i as f64, 9.0, 90.0));
    p.iter_mut().filter(|p| p.part == header).for_each(|p| p.x_mm = 3.0);
    let l = routed("wall", &d, p, 1);
    let across = |u: &Unrouted| (u.from.0 - 9.0) * (u.to.0 - 9.0) < 0.0;
    assert!(l.unrouted.len() == 4 && l.unrouted.iter().all(across), "{:?}", l.unrouted);
    assert!(l.tracks.iter().any(|t| t.from.0 > 9.0) && l.pours.len() == 2);
}

#[test]
fn the_same_input_gives_the_same_bytes() {
    let (d, p) = grown(Wanted { seed: 27, fill: 0.45, aspect: 1.0, below: 0.3, turns: Turns::Quarter });
    let bytes = |seed: u64| serde_json::to_vec(&route(&d, p.clone(), seed)).unwrap();
    let (first, second, other) = std::thread::scope(|s| {
        let threads = [s.spawn(|| bytes(1)), s.spawn(|| bytes(1)), s.spawn(|| bytes(2))];
        threads.map(|t| t.join().unwrap()).into()
    });
    assert!(first == second, "the same seed gives another board");
    assert!(first != other, "another seed gives the same board");
}

/// A small device, to be put where it does not belong.
fn few() -> Design {
    boards::device(
        "use passive, connector/header, power/ap2112k\ndevice T {\nnet V5 5V\nnet V3 3.3V\nnet GND ground\n\
         j: Header4\nj.P1 -- V5\nj.P2 -- GND\nj.P3 -- V3\nldo: Ap2112k33\nldo.VIN -- V5\nldo.EN -- V5\nldo.GND -- GND\nldo.VOUT -- V3\n\
         V5 -- ca: Cap(1uF, volts: 25V) -- GND\nV3 -- cb: Cap(1uF, volts: 25V) -- GND\nV3 -- r: Res(1k) -- j.P4\n\
         board { size 32mm x 18mm; test-points none }\n}",
    )
}

fn at(d: &Design, place: impl Fn(usize) -> (f64, f64, f64)) -> Vec<Placement> {
    let ids = d.real_parts().map(|(part, _)| part).enumerate();
    let lay = |(i, part)| {
        let (x_mm, y_mm, rot_deg) = place(i);
        Placement { part, x_mm, y_mm, rot_deg, face: Face::Top }
    };
    ids.map(lay).collect()
}

#[test]
fn strange_input_is_survived() {
    let d = few();
    let row = |i: usize| (3.0 + 4.0 * i as f64, 9.0, 90.0);
    let open = |l: &Layout| l.unrouted.len();

    // Nothing to connect: no nets at all, then a single pad.
    let mut bare = d.clone();
    bare.parts.iter_mut().for_each(|p| p.pins.iter_mut().for_each(|net| *net = None));
    let l = route(&bare, at(&bare, row), 1);
    assert!(l.tracks.is_empty() && l.vias.is_empty() && l.pours.is_empty() && open(&l) == 0);
    let ground = d.parts.iter().position(|p| p.pins.contains(&Some(d.ground))).unwrap();
    let pin = d.parts[ground].pins.iter().position(|net| *net == Some(d.ground)).unwrap();
    bare.parts[ground].pins[pin] = Some(d.ground);
    let l = routed("one", &bare, at(&bare, row), 1);
    assert!(l.tracks.is_empty() && open(&l) == 0);
    assert_eq!(route(&d, Vec::new(), 1), Layout::default());

    // No place for copper: beyond the edge, across it, on a board without a
    // middle, or with everything forbidden.
    let l = route(&d, at(&d, |i| (-50.0 - 4.0 * i as f64, 9.0, 0.0)), 1);
    assert!(l.tracks.is_empty() && l.vias.is_empty() && open(&l) == needed(&d), "{l:?}");
    routed("edge", &d, at(&d, |i| (0.0, 3.0 + 3.0 * i as f64, 0.0)), 1);
    for (width, height) in [(0.0, 0.0), (0.9, 40.0), (f64::NAN, 5.0)] {
        let mut small = d.clone();
        (small.board.width_mm, small.board.height_mm) = (width, height);
        let l = route(&small, at(&d, row), 1);
        assert!(l.tracks.is_empty() && l.vias.is_empty() && open(&l) > 0);
    }
    let mut shut = d.clone();
    shut.board.holes.push(BoardHole { x_mm: 12.0, y_mm: 9.0, thread_mm: 1.0, drill_mm: 1.0, keepout_mm: 60.0 });
    let l = route(&shut, at(&d, row), 1);
    assert!(l.tracks.is_empty() && l.vias.is_empty() && open(&l) == needed(&d));

    // Rules that leave no room.
    let mut coarse = d.clone();
    let r = &mut coarse.board.rules;
    (r.track_mm, r.power_track_mm, r.clearance_mm, r.via_mm) = (2.0, 4.0, 3.0, 5.0);
    let l = routed("coarse", &coarse, at(&coarse, row), 1);
    assert!(open(&l) > 0);

    // Everything in one place, and nowhere.
    let l = route(&d, at(&d, |_| (12.0, 9.0, 0.0)), 1);
    assert!(l.tracks.iter().all(|t| t.width_mm > 0.0));
    let l = route(&d, at(&d, |i| (12.0, if i == 0 { f64::NAN } else { f64::INFINITY }, 0.0)), 1);
    assert!(l.tracks.is_empty() && open(&l) == 0);
}

/// Pads narrower than the raster of the router is wide, and other rules than the
/// usual ones.
#[test]
fn fine_pads_and_other_rules() {
    let (mut d, p) = grown(Wanted { seed: 27, fill: 0.35, aspect: 1.0, below: 0.0, turns: Turns::Any });
    let r = &mut d.board.rules;
    (r.track_mm, r.clearance_mm, r.power_track_mm, r.via_mm, r.via_drill_mm) = (0.13, 0.15, 0.5, 0.45, 0.2);
    let l = routed("rules", &d, p.clone(), 1);
    assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
    let pads = d.defs.iter_mut().flat_map(|def| &mut def.footprints).flat_map(|f| &mut f.pads);
    pads.filter(|pad| pad.kind == PadKind::Smd).for_each(|pad| *(if pad.w < pad.h { &mut pad.w } else { &mut pad.h }) = 0.15);
    let l = routed("narrow", &d, p, 1);
    assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
}

/// The one with the most pads is poured, the other gets tracks; without any, all
/// are tracks.
#[test]
fn ground_can_be_there_twice_or_not_at_all() {
    let (mut d, p) = grown(Wanted { seed: 27, fill: 0.35, aspect: 1.0, below: 0.3, turns: Turns::Quarter });
    let supply = d.nets.iter().position(|n| n.kind == NetKind::Power).unwrap();
    d.nets[supply].kind = NetKind::Ground;
    let l = routed("two", &d, p.clone(), 1);
    assert!(l.unrouted.is_empty() && l.pours.len() == 2 && l.pours.iter().all(|x| x.net == d.ground), "{:?}", l.unrouted);
    d.nets.iter_mut().filter(|n| n.kind == NetKind::Ground).for_each(|n| n.kind = NetKind::Signal);
    let l = routed("none", &d, p, 1);
    assert!(l.unrouted.is_empty() && l.pours.is_empty(), "{:?}", l.unrouted);
}

/// Two pads of one net on top of each other need nothing more.
#[test]
fn pads_that_lie_on_each_other_are_connected() {
    let d = boards::device(
        "use passive\ndevice T {\nnet V 5V\nnet GND ground\nV -- a: Res(1k) -- GND\nV -- b: Res(1k) -- GND\n\
         board { size 20mm x 20mm; test-points none }\n}",
    );
    let l = route(&d, at(&d, |_| (10.0, 10.0, 0.0)), 1);
    assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
    let supply = d.nets.iter().position(|n| n.name == "V").unwrap();
    assert!(l.tracks.iter().all(|t| t.net != supply), "{:?}", l.tracks);
}

/// Pads below a case: their holes are the way to the area on the other side, and the router
/// adds none of its own there.
#[test]
fn heat_goes_through_the_board() {
    let dir = fresh("route-cooled");
    for (k, place) in ["", "place q bottom"].into_iter().enumerate() {
        let d = boards::device(&include_str!("cooled.nhl").replace("PLACE", place));
        let p = (1..20).find_map(|seed| placed(&d, seed, Turns::Quarter, 100_000)).expect("room for a few parts");
        let l = routed(&format!("cooled{k}"), &d, p, 1);
        assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
        let found = nihilo_fab::drc(&d, &l);
        // The router alone prints no designators.
        assert!(found.0.iter().all(|f| f.code == "F021"), "{found:#?}");
        std::fs::write(dir.join(format!("cooled{k}.json")), paper::numbers(&d, &l).to_string()).unwrap();
    }
    ask_kicad(&dir);
}

/// The boards of the campaign: from roomy to more than full.
fn wanted(seed: u64) -> Wanted {
    let i = seed as usize;
    Wanted {
        seed,
        fill: [0.15, 0.25, 0.35, 0.45, 0.55, 0.65][i % 6],
        aspect: [1.0, 1.4, 3.0, 5.0][i / 6 % 4],
        below: [0.0, 0.3, 0.7][i / 24 % 3],
        turns: [Turns::Quarter, Turns::Quarter, Turns::Eighth, Turns::Any][i / 6 % 7 % 4],
    }
}

/// A generated board with a place for every part. Where the search finds none,
/// the board grows a little.
fn grown(mut w: Wanted) -> (Design, Vec<Placement>) {
    loop {
        let d = generated(&w);
        if let Some(p) = placed(&d, w.seed, w.turns, 4000 * d.real_parts().count()) {
            return (d, p);
        }
        w.fill *= 0.92;
    }
}

/// The same from the directory `ROUTE_CACHE`, if it is there.
fn board(w: Wanted) -> (Design, Vec<Placement>) {
    let cache = std::env::var_os("ROUTE_CACHE").map(|dir| PathBuf::from(dir).join(format!("{}.json", w.seed)));
    if let Some(text) = cache.as_ref().and_then(|file| std::fs::read_to_string(file).ok()) {
        let (fill, p): (f64, Vec<Placement>) = serde_json::from_str(&text).unwrap();
        return (generated(&Wanted { fill, ..w }), p);
    }
    grown(w)
}

/// Random nets, far more tangled than those of a real circuit.
#[test]
#[ignore = "takes minutes; run it by hand after changes"]
fn tangles() {
    for seed in 0..24 {
        let parts = [20, 40, 60][seed as usize % 3];
        let (d, p) = (0..)
            .find_map(|k| {
                let d = tangled(seed, parts, [0.4, 0.5, 0.6, 0.7][seed as usize / 3 % 4] * 0.93f64.powi(k));
                placed(&d, seed, Turns::Quarter, 4000 * parts).map(|p| (d, p))
            })
            .unwrap();
        let t = busy();
        let l = routed(&format!("tangled{seed}"), &d, p, seed);
        let q = audit::quality(&d, &l);
        println!("{seed} full {:.2} parts {parts}: {} missing, {:.2} s, {q:?}", boards::crowding(&d), l.unrouted.len(), busy() - t);
    }
}

/// What came out of one board of the campaign.
struct Outcome {
    complete: bool,
    faults: usize,
    seconds: f64,
}

fn try_board(seed: u64, quick: bool) -> Outcome {
    let w = wanted(seed);
    let (mut d, p) = board(w);
    d.board.layers = std::env::var("ROUTE_LAYERS").map_or(2, |n| n.parse().expect("a number of layers"));
    let start = busy();
    let l = route(&d, p, seed);
    let seconds = busy() - start;
    let faults = if quick { Vec::new() } else { audit::audit(&d, &l) };
    let (full, parts, q) = (boards::crowding(&d), d.real_parts().count(), audit::quality(&d, &l));
    let mut text = format!("{seed:3} full {full:.2} aspect {:.1} below {:.1} {:?} parts {parts}: ", w.aspect, w.below, w.turns);
    text += &format!("{} missing, {} wrong, {seconds:.2} s, {q:?}\n", l.unrouted.len(), faults.len());
    for f in faults.iter().take(6) {
        text += &format!("     {seed}: {f}\n");
    }
    for u in &l.unrouted {
        text += &format!("     {seed}: missing {} from {:.2?} to {:.2?}\n", d.nets[u.net].name, u.from, u.to);
    }
    print!("{text}");
    keep(&format!("g{seed}"), &d, &l);
    Outcome { complete: l.unrouted.is_empty(), faults: faults.len(), seconds }
}

/// `cargo test --release --test route campaign -- --ignored --nocapture`
///
/// `ROUTE_FIRST` and `ROUTE_BOARDS` choose a range, `ROUTE_LAYERS` the layers of copper, `ROUTE_QUICK` leaves the
/// audit out, `ROUTE_OUT` keeps the boards in a directory.
#[test]
#[ignore = "takes minutes; run it by hand after changes"]
fn campaign() {
    let number = |name: &str, or: u64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(or);
    let (boards, quick) = (number("ROUTE_BOARDS", 240), std::env::var_os("ROUTE_QUICK").is_some());
    let next = AtomicU64::new(number("ROUTE_FIRST", 0));
    let work = || {
        let seeds = std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).filter(|seed| *seed < boards));
        seeds.map(|seed| try_board(seed, quick)).collect::<Vec<Outcome>>()
    };
    let all: Vec<Outcome> = std::thread::scope(|s| {
        let threads = [s.spawn(work), s.spawn(work)];
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    let failed = all.iter().filter(|o| !o.complete).count();
    let (faults, seconds) = (all.iter().map(|o| o.faults).sum::<usize>(), all.iter().map(|o| o.seconds).sum::<f64>());
    println!("{} boards, {failed} not complete, {faults} faults, {seconds:.1} s for routing", all.len());
    assert_eq!((failed, faults), (0, 0));
}
