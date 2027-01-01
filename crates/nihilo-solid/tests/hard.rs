//! What two solids share, against lengths that anybody can work out.

use nihilo_ir::solid::Pose;
use nihilo_solid::{Hard, Mesh};

fn bar() -> Hard {
    Hard::new(Mesh::block([0.0; 3], [100.0, 10.0, 10.0]))
}

#[test]
fn a_box_in_a_box() {
    let (a, here) = (bar(), Pose::default());
    let at = |x: f64, y: f64, z: f64| a.common(&here, &bar(), &Pose::at(x, y, z));
    assert_eq!(at(0.0, 0.0, 10.5), None);
    assert!(at(3.0, 2.0, 10.0).is_none_or(|c| c.thick_mm < 1e-9), "they lie on one another");
    let c = at(30.0, 2.0, 7.0).unwrap();
    assert!((c.thick_mm - 3.0).abs() < 1e-9 && (c.at_mm[2] - 8.5).abs() < 1e-9, "{c:?}");
    // Flush at the sides, one behind the other.
    assert!((at(96.0, 0.0, 0.0).unwrap().thick_mm - 4.0).abs() < 1e-9);
}

/// A corner pointing down goes 2 mm through a plane that is not where the origin is.
#[test]
fn a_corner_in_a_plate() {
    let plate = Hard::new(Mesh::block([-200.0, -200.0, -30.0], [200.0, 200.0, 0.0]));
    let there = Pose::at(5.0, 6.0, 7.0).turned([1.0, 2.0, 0.0], 25.0);
    // On edge: the lowest points are half a diagonal below the middle.
    let dice = Hard::new(Mesh::block([-10.0; 3], [10.0; 3]));
    let half = 200.0_f64.sqrt();
    let on_edge = |z: f64| Pose::at(20.0, -30.0, z).turned([1.0, 0.0, 0.0], 45.0);
    let on_edge = |z: f64| Pose { at_mm: [20.0, -30.0, z], ..on_edge(z) }.then(&there);
    let c = plate.common(&there, &dice, &on_edge(half - 2.0)).unwrap();
    assert!((c.thick_mm - 2.0).abs() < 1e-6, "{c:?}");
    assert!(plate.common(&there, &dice, &on_edge(half + 0.01)).is_none());
}

/// No surface meets another, and still one is in the other, whoever is asked.
#[test]
fn one_within_the_other() {
    let (big, small) = (Hard::new(Mesh::block([0.0; 3], [100.0; 3])), Hard::new(Mesh::block([0.0; 3], [8.0, 9.0, 7.0])));
    let (here, there) = (Pose::default(), Pose::at(40.0, 40.0, 40.0));
    for c in [big.common(&here, &small, &there), small.common(&there, &big, &here)] {
        assert!((c.unwrap().thick_mm - 7.0).abs() < 1e-9);
    }
    assert!(big.common(&here, &small, &Pose::at(140.0, 40.0, 40.0)).is_none());
}

/// Two crossed rods meet when their axes are nearer than the sum of their radii.
#[test]
fn crossed_rods() {
    let volume = Mesh::rod(10.0, 100.0, 0.01).volume();
    assert!((volume - std::f64::consts::PI * 1e4).abs() < 30.0, "{volume}");
    let rod = || Hard::new(Mesh::rod(10.0, 100.0, 0.01));
    let lying = |away: f64| Pose { at_mm: [-50.0, away, 50.0], ..Pose::default().turned([0.0, 1.0, 0.0], 90.0) };
    assert!(rod().common(&Pose::default(), &rod(), &lying(20.05)).is_none());
    let c = rod().common(&Pose::default(), &rod(), &lying(19.0)).unwrap();
    assert!((c.thick_mm - 1.0).abs() < 0.05, "{c:?}");
}

/// Of a cup whose foot is on the top of a table but for the last digit a ray may say that it is in there: not with all of it.
#[test]
fn what_stands_on_something_is_not_within_it() {
    let (table, cup) = (Hard::new(Mesh::block([-200.0, -300.0, 0.0], [200.0, 300.0, 20.0])), Hard::new(Mesh::rod(35.0, 95.0, 0.02)));
    for (x, y) in [(-10.0, 120.0), (0.0, 0.0), (33.3, -71.9)] {
        for digit in -40..=40 {
            let foot = Pose::at(x, y, 20.0 + f64::from(digit) * 2f64.powi(-48));
            for c in [table.common(&Pose::default(), &cup, &foot), cup.common(&foot, &table, &Pose::default())] {
                assert!(c.is_none_or(|c| c.thick_mm < 1e-6), "{digit}: {c:?}");
            }
        }
    }
    // And one that is in there as a whole is still found.
    let deep = Hard::new(Mesh::block([-5.0; 3], [5.0; 3]));
    let c = table.common(&Pose::default(), &deep, &Pose::at(0.0, 0.0, 10.0).turned([0.0, 0.0, 1.0], 0.7));
    assert!(c.is_some_and(|c| (c.thick_mm - 10.0).abs() < 1e-6), "{c:?}");
}
