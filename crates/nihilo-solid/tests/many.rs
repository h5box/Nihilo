//! Three hundred plates and brackets as nobody would choose them by hand: none may come out
//! wrong, and few may be refused.

use nihilo_ir::solid::{Form, Pose, SolidSpec};
use nihilo_solid::build;
use std::f64::consts::PI;

/// Uniform numbers from a fixed seed (splitmix64).
struct Dice(u64);

impl Dice {
    fn within(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        low + (high - low) * ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }
}

/// In four parts, which run side by side.
#[test]
fn volumes_of_random_brackets_1() {
    brackets(1);
}

#[test]
fn volumes_of_random_brackets_2() {
    brackets(2);
}

#[test]
fn volumes_of_random_brackets_3() {
    brackets(3);
}

#[test]
fn volumes_of_random_brackets_4() {
    brackets(4);
}

fn brackets(part: u64) {
    let mut dice = Dice(part);
    let (mut refused, mut simple) = (Vec::new(), 0);
    for case in 0..75 {
        let (w, d, t) = (dice.within(40.0, 120.0), dice.within(25.0, 60.0), dice.within(2.0, 10.0));
        let (h, wall) = (dice.within(20.0, 80.0), dice.within(2.0, 10.0));
        let tilt = |p: Pose, dice: &mut Dice| p.turned([0.3, -0.5, 1.0], if case % 2 == 0 { 0.0 } else { dice.within(0.0, 360.0) });
        let whole = tilt(Pose::default(), &mut dice);
        let hole = dice.within(1.0, 3.5);
        let (bend, corner, rim) = (dice.within(0.5, 8.0), dice.within(1.0, 4.0), dice.within(0.1, 0.4) * wall.min(h - t));
        let xs = [dice.within(0.35, 0.45), dice.within(0.75, 0.8)].map(|f| wall + 8.0 + (w - wall - 8.0) * f - 4.0);
        let holes: Vec<Pose> = xs.iter().flat_map(|x| [0.25, 0.75].map(|y| Pose::at(*x, d * y, -1.0).then(&whole))).collect();
        let place = Pose::at(0.0, d / 2.0, t + (h - t) / 2.0 + 4.0).turned([0.0, 1.0, 0.0], 90.0).then(&whole);
        let bore = dice.within(0.1, 0.2) * (h - t - 8.0).min(d);
        let s = SolidSpec::new("bracket", "")
            .add("foot", Form::Box { low: [0.0; 3], high: [w, d, t] }, &[whole])
            .add("wall", Form::Box { low: [0.0; 3], high: [wall, d, h] }, &[whole])
            .round("bend", bend, &[("wall.right", "foot.top")])
            .round("corners", corner, &[("foot.right", "foot.front"), ("foot.right", "foot.back")])
            .bevel("lip", rim, &[("wall.top", "wall.left")])
            .cut("holes", Form::Cylinder { radius: hole, height: t + 2.0 }, &holes)
            .cut("bore", Form::Cylinder { radius: bore, height: wall * 3.0 }, &[Pose::at(0.0, 0.0, -wall).then(&place)]);
        let missing = |r: f64| (1.0 - PI / 4.0) * r * r;
        let volume = (w * t + (h - t) * wall + missing(bend) - rim * rim / 2.0) * d
            - 2.0 * missing(corner) * t
            - 4.0 * PI * hole * hole * t
            - PI * bore * bore * wall;
        // What is rounded or bevelled may reach the holes; then the formula is not that simple.
        let middle = t + (h - t) / 2.0 + 4.0;
        let clear = wall + bend < xs[0] - hole && t + bend < middle - bore && middle + bore < h - rim && xs[1] + hole < w - corner;
        simple += usize::from(clear);
        match build(&s) {
            Err(e) => refused.push(format!("{case}: {}", e.message)),
            Ok(made) if clear => {
                assert!((made.volume() / volume - 1.0).abs() < 1e-8, "{case}: {} instead of {volume}", made.volume());
            }
            Ok(_) => {}
        }
    }
    assert!(simple > 35, "only {simple} say something");
    println!("{} of 75 refused: {refused:#?}", refused.len());
    assert!(refused.is_empty(), "{refused:#?}");
}
