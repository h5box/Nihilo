//! Air that goes along the board while a scenario says so: every load is judged in the air that it had itself.

mod support;

use nihilo_ir::{AirLoad, Aired, Copper, Design, Diag, End, Layout, PartStress, PhysicsReport, Pour, Severity, SimReport};
use nihilo_physics::{Heats, findings, heat, heat_with, warmth};
use support::{design, net, part, put, quiet_run, rectangle};

const ROOM: f64 = 40.0;
const LIMIT: f64 = 105.0;

/// 30 x 30 mm with copper all over both sides and a transistor with a land nearly as large, so that all of it is about equally warm.
fn board() -> (Design, Layout) {
    let mut d = design(
        "part Fet { class transistor; pin 1 S passive; pin 2 D passive; rating { theta-jb 0.8C/W; junction ..150C }
            footprint \"F\" { pad 1 rect 4mm x 0.5mm at 0mm -14.5mm; pad 2 rect 28mm x 28mm at 0mm 0mm }
            body 28mm x 28mm x 1mm }
        device T { net V 3.3V; net GND ground; q: Fet; q.D -- V; q.S -- GND; board { size 30mm x 30mm }
            limits { ambient 0C..40C; board-temperature 105C } }",
    );
    d.board.corner_mm = 0.0;
    let mut l = Layout::default();
    put(&d, &mut l, &[("q", 15.0, 15.0, 0.0)]);
    let whole = |name, layer| Pour { net: net(&d, name), layer: Copper(layer), polygons: vec![rectangle(0.0, 0.0, 30.0, 30.0)] };
    l.pours = vec![whole("V", 0), whole("GND", 1)];
    (d, l)
}

/// A stretch: from when on, how long, m/s, and watts on the average, in the worst second and in the end.
type Stretch = (f64, f64, f64, [f64; 3]);

fn run(d: &Design, name: &str, seconds: f64, airs: &[Stretch]) -> SimReport {
    let mut r = quiet_run(d, seconds);
    r.scenario = name.into();
    let q = part(d, "q");
    let watts = airs.iter().map(|a| a.1 * a.3[0]).sum::<f64>() / seconds;
    let second = airs.iter().map(|a| a.3[1]).fold(0.0, f64::max);
    r.nodes[0].parts[q] = PartStress { avg_watts: watts, second_watts: second, ..PartStress::default() };
    let of = |watts: f64| {
        let mut all = vec![0.0; d.parts.len()];
        all[q] = watts;
        all
    };
    let one = |&(at, seconds, speed, [avg, second, end]): &Stretch| Aired {
        at,
        seconds,
        speed,
        parts: of(avg).into_iter().zip(of(second)).map(|(a, s)| AirLoad { avg_watts: a, second_watts: s, ..AirLoad::default() }).collect(),
        busy: Vec::new(),
        end: End { seconds: 1.0, amps: of(0.0), watts: of(end), volts: Vec::new() },
    };
    if airs.iter().any(|a| a.2 > 0.0) {
        r.nodes[0].airs = airs.iter().map(one).collect();
    }
    r
}

fn judged(d: &Design, l: &Layout, runs: &[SimReport]) -> (PhysicsReport, Vec<Diag>) {
    let w = warmth(d, l, runs);
    let r = PhysicsReport {
        thermal: w.thermal,
        lasting: w.lasting,
        endurance: w.endurance,
        ten_minutes: w.ten_minutes,
        seldom: w.seldom,
        winds: w.winds,
        calms: w.calms,
        ..PhysicsReport::default()
    };
    let found: Vec<Diag> = findings(d, &r).0.into_iter().filter(|x| x.code == "P001" || x.code == "P016").collect();
    found.iter().for_each(|x| println!("{:?} {} {}", x.severity, x.code, x.message));
    (r, found)
}

fn errors(found: &[Diag]) -> usize {
    found.iter().filter(|x| x.severity == Severity::Error).count()
}

/// 3 W are too much for this board in still air and nothing in a wind of 8 m/s; 0.3 W are nothing in still air.
#[test]
fn every_load_has_the_air_of_its_own_scenario() {
    let (d, l) = board();
    let still = |name, watts| run(&d, name, 2.0, &[(0.0, 2.0, 0.0, [watts; 3])]);
    let windy = |name, speed, watts| run(&d, name, 2.0, &[(0.0, 2.0, speed, [watts; 3])]);
    assert!(errors(&judged(&d, &l, &[still("full", 3.0)]).1) > 0);
    let (r, found) = judged(&d, &l, &[still("rest", 0.3), windy("full", 8.0, 3.0)]);
    assert_eq!(errors(&found), 0, "{found:?}");
    // Each by itself comes out the same, to the last bit.
    let alone = |watts: f64, air: f64| heat_with(&d, &l, &Heats { watts: &[watts], air, ..Heats::default() }, ROOM);
    assert_eq!(r.thermal.as_ref(), Some(&alone(0.3, 0.0)));
    assert_eq!(r.thermal.as_ref(), Some(&heat(&d, &l, &[0.3], ROOM)));
    assert_eq!((r.winds.len(), &r.winds[0].thermal, &r.winds[0].without), (1, &alone(3.0, 8.0), &alone(3.0, 0.0)));
    assert_eq!(r.warmest(), Some(&r.winds[0].thermal));
    // The same load without a wind in any scenario is too much, whatever wind another one has, and a weak wind does not help a strong load.
    assert!(errors(&judged(&d, &l, &[still("full", 3.0), windy("less", 8.0, 0.3)]).1) > 0);
    let (r, found) = judged(&d, &l, &[windy("full", 0.1, 3.0), windy("less", 8.0, 0.3)]);
    assert!(errors(&found) > 0 && r.winds.len() == 2);
    assert!(found.iter().any(|x| x.message.starts_with("in air of 0.1m/s (`full`): ")), "{found:?}");
}

/// Without `air` in any scenario nothing changes.
#[test]
fn still_air_is_as_before() {
    let (d, l) = board();
    let (r, _) = judged(&d, &l, &[run(&d, "one", 3.0, &[(0.0, 3.0, 0.0, [0.5, 1.5, 0.5])])]);
    assert_eq!(r.thermal, Some(heat(&d, &l, &[0.5], ROOM)));
    assert_eq!(r.lasting, Some(heat(&d, &l, &[1.5], ROOM)));
    assert!(r.winds.is_empty() && r.calms.is_empty());
}

/// A plate that is equally warm all over and stores `C` gets warmer by `(3 W - what it gives off) / C` every second, and what it gives off
/// at a temperature are the watts with which it rests there.
#[test]
fn nobody_has_shown_what_happens_without_the_wind() {
    let (d, l) = board();
    let (r, found) = judged(&d, &l, &[run(&d, "full", 2.0, &[(0.0, 2.0, 8.0, [3.0; 3])])]);
    let said: Vec<&Diag> = found.iter().filter(|x| x.code == "P016").collect();
    assert_eq!((said.len(), errors(&found)), (1, 0), "{found:?}");
    let hottest = |t: &nihilo_ir::ThermalReport| f64::from(t.board_c.iter().copied().fold(f32::MIN, f32::max));
    let (with, without) = (hottest(&r.winds[0].thermal), hottest(&r.winds[0].without));
    // Laminate of 1.9 J/cm3K, as docs/PHYSICS.md takes it, and copper of 3.45.
    let stores = 30.0 * 30.0 * (1.53 * 1.9 + 0.07 * 3.45) * 1e-3;
    let rests = |watts: f64| hottest(&heat(&d, &l, &[watts], ROOM));
    let (mut by_hand, mut watts, step) = (0.0, 0.0, 0.05);
    while rests(watts) < LIMIT {
        let (low, high) = (rests(watts).max(with), rests(watts + step).min(LIMIT));
        by_hand += (high - low).max(0.0) * stores / (3.0 - watts - step / 2.0);
        watts += step;
    }
    let seconds = said[0].data["seconds"].as_f64().unwrap();
    println!("{with:.1} C in the wind, {without:.1} C without, too hot after {seconds:.1} s, by hand {by_hand:.1} s");
    assert!((seconds / by_hand - 1.0).abs() < 0.1);
    assert!(said[0].message.contains(&format!("{seconds:.0} s after it stops")), "{}", said[0].message);
    // A load that still air bears needs no such scenario.
    let (_, found) = judged(&d, &l, &[run(&d, "less", 2.0, &[(0.0, 2.0, 8.0, [0.5; 3])])]);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_wind_that_stops() {
    let (d, l) = board();
    let story = |after: [f64; 3], seconds: f64| {
        let airs = [(0.0, 2.0, 8.0, [3.0; 3]), (2.0, seconds, 0.0, after)];
        judged(&d, &l, &[run(&d, "stops", 2.0 + seconds, &airs)])
    };
    // The load goes on: too hot, and P016 has nothing to add.
    let (r, found) = story([3.0; 3], 3.0);
    assert!(errors(&found) > 0 && found.iter().all(|x| x.code == "P001"), "{found:?}");
    assert!(r.calms[0].shown && r.calms[0].after == 8.0);
    // The program notices within a second and switches off: that second is no load for good.
    let (r, found) = story([1.0, 3.0, 0.0], 3.0);
    assert!(found.is_empty(), "{found:?}");
    assert!(r.calms[0].shown);
    // It notices far too late.
    let (_, found) = story([2.5, 3.0, 0.0], 600.0);
    assert!(found.iter().any(|x| x.message.starts_with("within the 600s of `stops` after the air has stopped: ")), "{found:?}");
    // A stop under a load that needs no wind shows nothing about the one that does.
    let airs = [(0.0, 2.0, 8.0, [0.3; 3]), (2.0, 2.0, 0.0, [0.0; 3])];
    let full = run(&d, "full", 2.0, &[(0.0, 2.0, 8.0, [3.0; 3])]);
    let (_, found) = judged(&d, &l, &[run(&d, "weak", 4.0, &airs), full]);
    assert_eq!(found.iter().filter(|x| x.code == "P016").count(), 1, "{found:?}");
}

/// What a motor takes until its fan blows lasts as long as it does, and not for good.
#[test]
fn until_the_wind_comes() {
    let (d, l) = board();
    let story = |seconds: f64| {
        judged(
            &d,
            &l,
            &[run(
                &d,
                "starts",
                seconds + 2.0,
                &[(0.0, seconds, 0.0, [6.0, if seconds < 1.0 { 0.0 } else { 6.0 }, 6.0]), (seconds, 2.0, 8.0, [0.5; 3])],
            )],
        )
        .1
    };
    assert!(story(0.5).is_empty());
    let found = story(300.0);
    assert!(found.iter().any(|x| x.message.starts_with("within the 300s of `starts` before the air comes: ")), "{found:?}");
}

/// Before the wind comes a board is as warm as the scenarios without any make it. What that alone breaks is told there, and is no news
/// of the half second before the wind.
#[test]
fn what_still_air_breaks_is_told_once() {
    let (d, l) = board();
    let still = run(&d, "still", 2.0, &[(0.0, 2.0, 0.0, [3.0; 3])]);
    let starts = |seconds, watts: f64| run(&d, "starts", seconds + 2.0, &[(0.0, seconds, 0.0, [watts; 3]), (seconds, 2.0, 8.0, [0.5; 3])]);
    let (r, found) = judged(&d, &l, &[still.clone(), starts(0.5, 1.0)]);
    let alone = judged(&d, &l, &[still]).1;
    assert!(r.calms[0].thermal.board_c.iter().any(|c| f64::from(*c) > LIMIT) && errors(&alone) > 0);
    assert_eq!(found, alone);
    // What it breaks beyond that is told still.
    let mild = run(&d, "still", 2.0, &[(0.0, 2.0, 0.0, [0.5; 3])]);
    assert!(errors(&judged(&d, &l, &[mild, starts(300.0, 6.0)]).1) > 0);
}
