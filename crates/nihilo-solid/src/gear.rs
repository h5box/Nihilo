//! What a cycloidal gear carries and how much it rattles.
//!
//! Every roller touches the flank of a disc along a line, and so does every output pin its hole. A
//! contact gives way like a line contact of the disc's material, by the same force per
//! millimetre however hard it is pressed. With play only few of them carry: the ones that are
//! reached first when the disc turns. So the play is part of the strength.

use nihilo_ir::gear::Cycloid;
use nihilo_ir::solid::Material;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Load {
    /// Force on the roller and on the output pin that carry most, newtons.
    pub roller_n: f64,
    pub pin_n: f64,
    /// On the bearing of one disc.
    pub bearing_n: f64,
    /// Highest pressure in the middle of a contact, MPa, by Hertz.
    pub pressure_mpa: f64,
    /// How many times the torque could be before the material of the disc begins to give way for good.
    pub safety: f64,
    /// By which the output turns under the torque, the play not counted, in degrees.
    pub twist_deg: f64,
}

/// Steel of pins: modulus in MPa and Poisson's ratio, as in EN 1993-1-1, 3.2.6.
const STEEL: (f64, f64) = (210e3, 0.3);
/// A line contact begins to yield below its surface at so many times the yield strength, after
/// Tresca: K. L. Johnson, Contact Mechanics, 1985, section 6.1.
const YIELD: f64 = 1.67;
/// Of the crank, within a turn.
const POSITIONS: u32 = 144;

/// One contact: how far from the middle of the disc its force passes, the way that it is open
/// for, and the curvature of both sides together.
struct Contact {
    lever_mm: f64,
    open_mm: f64,
    direction: [f64; 2],
    curvature: f64,
}

impl Contact {
    /// The angle by which the disc turns before it touches.
    fn reached(&self) -> f64 {
        self.open_mm / self.lever_mm
    }
}

/// How far a disc turns until its contacts, in the order in which they are reached, give a torque.
fn turned(contacts: &[Contact], stiffness: f64, torque: f64) -> f64 {
    let (mut squares, mut open) = (0.0, 0.0);
    let mut angle = f64::INFINITY;
    for c in contacts {
        if c.reached() >= angle {
            break;
        }
        squares += c.lever_mm * c.lever_mm;
        open += c.lever_mm * c.open_mm;
        angle = (torque / stiffness + open) / squares;
    }
    angle
}

fn force(c: &Contact, stiffness: f64, angle: f64) -> f64 {
    stiffness * (angle * c.lever_mm - c.open_mm).max(0.0)
}

/// Where a rising function from 0 to `high` crosses zero.
fn zero(high: f64, f: impl Fn(f64) -> f64) -> f64 {
    let (mut low, mut high) = (0.0, high);
    for _ in 0..45 {
        let middle = (low + high) / 2.0;
        if f(middle) < 0.0 { low = middle } else { high = middle }
    }
    (low + high) / 2.0
}

/// The contacts of a disc that keep it from turning one way (`way` 1 or -1), at rollers and at pins.
fn contacts(g: &Cycloid, crank: f64, way: f64, play_mm: f64) -> [Vec<Contact>; 2] {
    let useful = |c: &Contact| c.lever_mm > 1e-6 * g.ring_mm;
    let roller = |i: u32| {
        let t = crank / f64::from(g.lobes) + TAU * f64::from(i) / f64::from(g.rollers());
        // Of the flank, which runs counter-clockwise: the force on it points to its left.
        let (on, d) = (g.flank(t), g.slope(t));
        let push = [-d[1], d[0]];
        Contact {
            lever_mm: way * (on[1] * push[0] - on[0] * push[1]),
            open_mm: play_mm,
            direction: push,
            curvature: 2.0 / g.roller_mm + g.curvature(t),
        }
    };
    // The pins stand off the middles of their holes by the offset, all in the direction of the
    // crank. Seen from the disc that direction turns back with it.
    let seen = crank * (1.0 + 1.0 / f64::from(g.lobes));
    let pin = |i: u32| {
        let at = TAU * f64::from(i) / f64::from(g.outputs);
        Contact {
            lever_mm: way * g.output_ring_mm / 2.0 * (at - seen).sin(),
            open_mm: play_mm,
            direction: [-seen.cos(), -seen.sin()],
            curvature: 2.0 / g.output_mm - 2.0 / g.window_mm(),
        }
    };
    let mut both = [(0..g.rollers()).map(roller).filter(useful).collect(), (0..g.outputs).map(pin).filter(useful).collect::<Vec<_>>()];
    for one in &mut both {
        one.sort_by(|a, b| a.reached().total_cmp(&b.reached()));
    }
    both
}

/// The crank of the first disc and of the last, over a turn.
fn positions(g: &Cycloid) -> impl Iterator<Item = [f64; 2]> {
    let ahead = if g.discs == 2 { PI } else { 0.0 };
    (0..POSITIONS).map(move |i| TAU * f64::from(i) / f64::from(POSITIONS)).map(move |crank| [crank, crank + ahead])
}

/// Degrees that the output can be turned to and fro while the crank stands: the least and the most
/// over a turn. `play_mm` is what is open at every contact.
pub fn backlash_deg(g: &Cycloid, play_mm: f64) -> [f64; 2] {
    let mut out = [f64::INFINITY, 0.0f64];
    for cranks in positions(g) {
        let one_way = |way: f64| {
            let disc = |crank: f64| contacts(g, crank, way, play_mm).iter().map(|c| turned(c, 1.0, 0.0)).sum::<f64>();
            disc(cranks[0]).min(disc(cranks[1]))
        };
        let both = (one_way(1.0) + one_way(-1.0)).to_degrees();
        out = [out[0].min(both), out[1].max(both)];
    }
    out
}

/// The hardest moment of a turn while the output is held by a torque in newton metres.
pub fn load(g: &Cycloid, disc: &Material, torque_nm: f64) -> Load {
    let of = |(modulus, poisson): (f64, f64)| (1.0 - poisson * poisson) / modulus;
    let modulus = 1.0 / (of((disc.modulus_mpa, disc.poisson)) + of(STEEL));
    let stiffness = PI / 4.0 * modulus * g.thick_mm;
    let torque = torque_nm.abs() * 1e3;
    let mut worst = Load { roller_n: 0.0, pin_n: 0.0, bearing_n: 0.0, pressure_mpa: 0.0, safety: f64::INFINITY, twist_deg: 0.0 };
    let discs = g.discs as usize;
    for cranks in positions(g) {
        for way in [1.0, -1.0] {
            let sets: Vec<_> = cranks[..discs].iter().map(|c| contacts(g, *c, way, g.play_mm)).collect();
            let angle = |set: &[Vec<Contact>; 2], torque: f64| set.iter().map(|c| turned(c, stiffness, torque)).sum::<f64>();
            let first = sets.iter().map(|s| angle(s, 0.0)).fold(f64::INFINITY, f64::min);
            // All discs turn the output by the same angle, so the first one carries what the second does not.
            let share = |set: &[Vec<Contact>; 2], at: f64| {
                if angle(set, 0.0) >= at { 0.0 } else { zero(torque, |t| angle(set, t) - at) }
            };
            let shares: Vec<f64> = match &sets[..] {
                [a, b] => {
                    let alone = angle(a, torque).min(angle(b, torque)) - first;
                    let at = first + zero(alone, |x| share(a, first + x) + share(b, first + x) - torque);
                    vec![share(a, at), torque - share(a, at)]
                }
                _ => vec![torque],
            };
            let held = sets.iter().zip(&shares).filter(|(_, t)| **t > 0.0).map(|(s, t)| angle(s, *t)).fold(0.0, f64::max);
            worst.twist_deg = worst.twist_deg.max((held - first).to_degrees());
            for (set, torque) in sets.iter().zip(&shares) {
                let mut sum = [0.0, 0.0];
                for (c, most) in set.iter().zip([&mut worst.roller_n, &mut worst.pin_n]) {
                    let angle = turned(c, stiffness, *torque);
                    for one in c {
                        let f = force(one, stiffness, angle);
                        *most = most.max(f);
                        sum = [sum[0] + f * one.direction[0], sum[1] + f * one.direction[1]];
                        let pressure = (f / g.thick_mm * modulus * one.curvature / PI).sqrt();
                        worst.pressure_mpa = worst.pressure_mpa.max(pressure);
                    }
                }
                worst.bearing_n = worst.bearing_n.max(sum[0].hypot(sum[1]));
            }
        }
    }
    worst.safety = (YIELD * disc.strength_mpa / worst.pressure_mpa).powi(2);
    worst
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reducer() -> Cycloid {
        Cycloid {
            name: "Reducer".into(),
            lobes: 15,
            roller_mm: 6.0,
            roller_length_mm: 24.0,
            ring_mm: 80.0,
            offset_mm: 1.5,
            discs: 1,
            thick_mm: 8.0,
            gap_mm: 1.0,
            bearing_mm: [25.0, 37.0, 7.0],
            outputs: 6,
            output_mm: 6.0,
            output_length_mm: 26.0,
            output_ring_mm: 54.0,
            screws: None,
            play_mm: 0.1,
            torque_nm: None,
            span: None,
        }
    }

    fn pa12() -> Material {
        Material::named("PA12").unwrap()
    }

    /// Without play the books have closed formulas (Kudryavtsev, Lehmann): the hardest roller takes
    /// 4 T / (K z r), with K = offset times rollers over the radius r of their circle and z
    /// lobes, and the hardest of n pins 4 T / (n R).
    #[test]
    fn without_play_the_formulas_hold() {
        let g = Cycloid { play_mm: 1e-9, outputs: 24, ..reducer() };
        let l = load(&g, &pa12(), 10.0);
        let k = 1.5 * 16.0 / 40.0;
        let (roller, pin) = (4.0 * 10e3 / (k * 15.0 * 40.0), 4.0 * 10e3 / (24.0 * 27.0));
        assert!((l.roller_n / roller - 1.0).abs() < 0.03, "{} {roller}", l.roller_n);
        assert!((l.pin_n / pin - 1.0).abs() < 0.03, "{} {pin}", l.pin_n);
    }

    /// The first flank to touch has the longest lever, offset times lobes, and the first pin that of
    /// its circle: play over lever, both ways. No position is better, and the worst has them
    /// half a step away.
    #[test]
    fn backlash_is_play_over_lever() {
        let [least, most] = backlash_deg(&reducer(), 0.1);
        let best = (2.0 * 0.1 / (1.5 * 15.0) + 2.0 * 0.1 / 27.0f64).to_degrees();
        assert!(least >= best * (1.0 - 1e-9) && least < 1.02 * best, "{least} {best}");
        assert!(most < 1.12 * best, "{most} {best}");
        let twice = backlash_deg(&reducer(), 0.2);
        assert!((twice[1] / most - 2.0).abs() < 1e-9);
    }

    /// Two discs share, play makes few carry many, and more torque brings more of them in.
    #[test]
    fn play_costs_strength() {
        let one = load(&reducer(), &pa12(), 12.0);
        let two = load(&Cycloid { discs: 2, ..reducer() }, &pa12(), 12.0);
        let tight = load(&Cycloid { discs: 2, play_mm: 0.01, ..reducer() }, &pa12(), 12.0);
        assert!(two.roller_n < one.roller_n && tight.roller_n < 0.75 * two.roller_n, "{one:?} {two:?} {tight:?}");
        assert!(two.twist_deg < one.twist_deg);
        let heavy = load(&reducer(), &pa12(), 24.0);
        assert!(heavy.roller_n < 2.0 * one.roller_n && heavy.safety < one.safety, "{heavy:?}");
        // All that turns the disc pushes it off its bearing.
        assert!(one.bearing_n > 12e3 / (1.5 * 15.0), "{one:?}");
    }
}
