//! A film shows what the engine did.

mod common;

use common::*;
use nihilo_motion::space::*;
use nihilo_motion::*;

/// Plays a script and asks for all poses a hundred times per second.
fn shot(b: &Bodies, start: &str, orders: &[String], pictures: usize) -> Vec<Vec<Pose>> {
    let mut script = format!("start\n{start}poses\n");
    for i in 1..pictures {
        // The next order every second.
        if let Some(order) = orders.get(i / 100).filter(|_| i % 100 == 0) {
            script += order;
        }
        script += "step 10 0.001\nposes\n";
    }
    let pose = |v: &[f64]| Pose { at: [v[0], v[1], v[2]], turn: Turn([v[3], v[4], v[5], v[6]]) };
    Engine::new(b).play(&script).iter().map(|v| v.chunks(7).map(pose).collect()).collect()
}

/// Greatest distance between two places of one point of a link that lies 0.1 m from its origin, in metres; as a share
/// of the way from the world's origin where that is more than 1 m, for there an angle weighs more.
fn off(ours: &[Pose], theirs: &[Pose]) -> f64 {
    let points = [[0.1, 0.0, 0.0], [0.0, 0.1, 0.0], [0.0, 0.0, 0.1]];
    let one = |(a, b): (&Pose, &Pose)| points.iter().map(|&p| norm(sub(a.apply(p), b.apply(p)))).fold(0.0, f64::max) / norm(b.at).max(1.0);
    ours.iter().zip(theirs).map(one).fold(0.0, f64::max)
}

#[test]
fn a_film_is_small_and_true() {
    let arm = read(SO101);
    let order = |side: f64| {
        let one = |((i, _), to): ((usize, &Axis), f64)| format!("servo {i} 17.8 0.6 {} 3.35\n", side * to);
        arm.axes().zip([1.0, -0.9, 0.8, 1.2, -2.0, 1.0]).map(one).collect::<String>()
    };
    let orders: Vec<String> = (0..10).map(|i| order(if i % 2 == 0 { 1.0 } else { -0.5 })).collect();
    let zoo = read(include_str!("zoo.xml"));
    let flyer = zoo.link("flyer").unwrap();
    let tumble = format!("free {flyer} 0 1 1 1 0 0 0 1 0 3 4 -3 2\n");
    for (b, start, orders, pictures, limit) in [(&arm, &orders[0], &orders[..], 1001, 15_000), (&zoo, &tumble, &[], 201, 30_000)] {
        let seen = shot(b, start, orders, pictures);
        assert!(off(&seen[0], &seen[pictures / 2]) > 0.05, "nothing moved");
        let film = Film::new(b, 0.01, &seen);
        let text = serde_json::to_string(&film).unwrap();
        let film: Film = serde_json::from_str(&text).unwrap();
        let worst = seen.iter().enumerate().map(|(i, p)| off(&film.poses(i as f64 * 0.01), p)).fold(0.0, f64::max);
        let tracks = serde_json::to_string(&film.tracks).unwrap().len();
        println!(
            "{}: {} s, {tracks} bytes of motion in {}, off by {:.2} mm",
            b.name,
            (pictures - 1) as f64 / 100.0,
            text.len(),
            worst * 1e3
        );
        assert!(worst < 1e-3 && tracks < limit);
        assert_eq!(film.poses(-1.0), film.poses(0.0));
        assert_eq!(film.poses(1e9), film.poses((pictures - 1) as f64 * 0.01));
    }
}

/// Twice round and back: angles count on, and what goes evenly needs two moments.
#[test]
fn turns_are_counted() {
    let mut b = read(SO101);
    b.links.truncate(2);
    let axis = b.links[1].joint.axis_mut().unwrap();
    axis.range = None;
    let there: Vec<f64> = (0..=100).chain((0..100).rev()).map(|i| f64::from(i) * 0.13).collect();
    let seen: Vec<_> = there.iter().map(|&q| b.poses(&[0.0, q])).collect();
    let film = Film::new(&b, 0.1, &seen);
    assert_eq!(film.tracks.len(), 1);
    assert_eq!((&film.tracks[0].after, &film.tracks[0].by), (&vec![0, 100, 100], &vec![0, 130_000, -130_000]));
    // Half way between two pictures.
    let [x, y] = [film.poses(5.05), b.poses(&[0.0, 50.5 * 0.13])].map(|p| p[1].apply([1.0, 0.0, 0.0]));
    assert!(norm(sub(x, y)) < 1e-9);
}

#[test]
fn an_empty_film() {
    let b = read(SO101);
    let film = Film::new(&b, 0.01, &[]);
    assert_eq!(film.poses(1.0).len(), b.links.len());
}

/// Curves of any size stay within 0.15 % of their span and need few bytes.
#[test]
fn curves_are_small_and_true() {
    let b = read(SO101);
    let mut film = Film::new(&b, 0.01, &vec![b.poses(&vec![0.0; b.links.len()]); 1001]);
    for (size, middle) in [(3.0, 0.0), (4e-5, 0.0), (7e4, 1e5), (40.0, 60.0), (0.0, 12.0), (0.0, 0.0)] {
        let values: Vec<f64> =
            (0..=1000).map(|i| f64::from(i) * 0.01).map(|t| middle + size * (3.0 * t).sin() * (-0.2 * t).exp()).collect();
        film.curve(1, Quantity::Torque, &values, None);
        let curve = film.curves.last().unwrap();
        let worst = values.iter().enumerate().map(|(i, v)| (curve.at(i as f64) - v).abs()).fold(0.0, f64::max);
        let span = if size > 0.0 { 2.0 * size } else { middle.max(1e-3) };
        let bytes = serde_json::to_string(curve).unwrap().len();
        println!("{size} around {middle}: off by {worst:.1e}, {bytes} bytes");
        assert!(worst <= 1.5e-3 * span && bytes < 1500);
    }
}

/// A rod reaches from ball to ball in every picture, whichever way its links turn: its own shape stays as long as it is.
#[test]
fn a_rod_goes_with_both_of_its_links() {
    let arm = read(SO101);
    let (one, other) = (arm.links.len() - 1, 1);
    let at = [[0.01, -0.02, 0.03], [0.0, 0.04, -0.01]];
    let rod = Rod { name: "r".into(), link: [Some(one), Some(other)], at, length: 0.2, stiffness: 1e6, damping: 0.0, radius: Some(2e-3) };
    let mut b = arm.clone();
    b.rods = vec![rod.clone(), Rod { link: [None, Some(other)], radius: None, ..rod }];
    for q in [0.0, 0.4, -0.9] {
        let poses = b.poses(&vec![q; b.links.len()]);
        let film = Film::new(&b, 1.0, std::slice::from_ref(&poses));
        let film: Film = serde_json::from_str(&serde_json::to_string(&film).unwrap()).unwrap();
        assert_eq!(film.rods.len(), 2);
        for (t, from) in film.rods.iter().zip([poses[one].apply(at[0]), at[0]]) {
            let (to, pose) = (poses[other].apply(at[1]), t.pose(&poses));
            let half = norm(sub(to, from)) / 2.0;
            let off = norm(sub(pose.apply([0.0, 0.0, -half]), from)).max(norm(sub(pose.apply([0.0, 0.0, half]), to)));
            assert!(off < 1e-12, "{off} m at {q} rad");
            assert!(matches!(t.shape, Shape::Cylinder { half, .. } if half == 0.1));
        }
    }
}
