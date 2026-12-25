//! What a cycloidal gear carries and how much it rattles.
//!
//! Every roller touches the flank of a disc along a line, and so does every output pin its hole. A
//! contact gives way like a line contact of the disc's material, by the same force per
//! millimetre however hard it is pressed. With play only few of them carry: the ones that are
//! reached first when the disc turns. So the play is part of the strength.

use nihilo_ir::gear::Cycloid;
use nihilo_ir::math::Exact as _;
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
    /// Of the work at the crank, what comes out: the mean over a turn. Known with a coefficient of friction.
    pub efficiency: Option<f64>,
    /// Turns of the output that nine of ten bearings in the discs outlive, by ISO 281. Known with a load rating.
    pub turns: Option<f64>,
}

/// Steel of pins: modulus in MPa and Poisson's ratio, as in EN 1993-1-1, 3.2.6.
const STEEL: (f64, f64) = (210e3, 0.3);
/// A line contact begins to yield below its surface at so many times the yield strength, after
/// Tresca: K. L. Johnson, Contact Mechanics, 1985, section 6.1.
const YIELD: f64 = 1.67;
/// Of the crank, within a turn.
const POSITIONS: u32 = 144;
/// Of a deep groove ball bearing, at half its bore: SKF, Rolling bearings, "Estimating the frictional moment".
const BALLS: f64 = 0.0015;

/// One contact: how far from the middle of the disc its force passes, the way that it is open
/// for, and the curvature of both sides together.
struct Contact {
    lever_mm: f64,
    open_mm: f64,
    direction: [f64; 2],
    curvature: f64,
    /// How far the disc slides along it while the crank turns by a radian, mm.
    slip_mm: f64,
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
    // Seen from the disc the direction of the crank turns back with it.
    let seen = crank * (1.0 + 1.0 / f64::from(g.lobes));
    let useful = |c: &Contact| c.lever_mm > 1e-6 * g.ring_mm;
    let roller = |i: u32| {
        let t = crank / f64::from(g.lobes) + TAU * f64::from(i) / f64::from(g.rollers());
        // Of the flank, which runs counter-clockwise: the force on it points to its left.
        let (on, d) = (g.flank(t), g.slope(t));
        let push = [-d[1], d[0]];
        // The disc turns back by one lobe in a turn while its middle goes round with the crank. The rollers stand.
        let back = -1.0 / f64::from(g.lobes);
        let moves = [-back * on[1] - g.offset_mm * seen.sin_(), back * on[0] + g.offset_mm * seen.cos_()];
        Contact {
            lever_mm: way * (on[1] * push[0] - on[0] * push[1]),
            open_mm: play_mm,
            direction: push,
            curvature: 2.0 / g.roller_mm + g.curvature(t),
            slip_mm: (moves[0] * d[0] + moves[1] * d[1]).abs(),
        }
    };
    // The pins stand off the middles of their holes by the offset, all in the direction of the
    // crank. They turn as fast as the disc, so it goes round them in a circle.
    let pin = |i: u32| {
        let at = TAU * f64::from(i) / f64::from(g.outputs);
        Contact {
            lever_mm: way * g.output_ring_mm / 2.0 * (at - seen).sin_(),
            open_mm: play_mm,
            direction: [-seen.cos_(), -seen.sin_()],
            curvature: 2.0 / g.output_mm - 2.0 / g.window_mm(),
            slip_mm: g.offset_mm,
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
    let mut worst = Load {
        roller_n: 0.0,
        pin_n: 0.0,
        bearing_n: 0.0,
        pressure_mpa: 0.0,
        safety: f64::INFINITY,
        twist_deg: 0.0,
        efficiency: None,
        turns: None,
    };
    // Sums over all positions: force times way at the contacts, and force on the bearings of each disc, plain and cubed.
    let (mut rubbed, mut pushed, mut cubed) = (0.0, [0.0; 2], [0.0; 2]);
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
            for (disc, (set, torque)) in sets.iter().zip(&shares).enumerate() {
                let mut sum = [0.0, 0.0];
                for (c, most) in set.iter().zip([&mut worst.roller_n, &mut worst.pin_n]) {
                    let angle = turned(c, stiffness, *torque);
                    for one in c {
                        let f = force(one, stiffness, angle);
                        *most = most.max(f);
                        rubbed += f * one.slip_mm;
                        sum = [sum[0] + f * one.direction[0], sum[1] + f * one.direction[1]];
                        let pressure = (f / g.thick_mm * modulus * one.curvature / PI).sqrt();
                        worst.pressure_mpa = worst.pressure_mpa.max(pressure);
                    }
                }
                let bearing = sum[0].hypot_(sum[1]);
                worst.bearing_n = worst.bearing_n.max(bearing);
                pushed[disc] += bearing;
                cubed[disc] += bearing.powi_(3);
            }
        }
    }
    // Both ways count alike.
    let mean = |sum: f64| sum / f64::from(2 * POSITIONS);
    // The rings of these bearings turn against each other by a little more than the crank does.
    let rolls = 1.0 + 1.0 / f64::from(g.lobes);
    if let Some(friction) = g.friction {
        let useful = torque / f64::from(g.lobes);
        let balls = BALLS * mean(pushed[0] + pushed[1]) * g.bearing_mm[0] / 2.0 * rolls;
        worst.efficiency = Some(useful / (useful + friction * mean(rubbed) + balls + 1000.0 * g.drag_nm));
    }
    if let Some(rated) = g.bearing_n {
        let equal = mean(cubed[0].max(cubed[1])).cbrt_();
        worst.turns = Some(1e6 * (rated / equal).powi_(3) / rolls / f64::from(g.lobes));
    }
    worst.safety = (YIELD * disc.strength_mpa / worst.pressure_mpa).powi_(2);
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
            bearing_n: None,
            outputs: 6,
            output_mm: 6.0,
            output_length_mm: 26.0,
            output_ring_mm: 54.0,
            screws: None,
            play_mm: 0.1,
            torque_nm: None,
            friction: None,
            drag_nm: 0.0,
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

    /// The flank follows its rollers, so the disc moves along them and never into them. That also proves which way
    /// it turns.
    #[test]
    fn a_disc_slides_and_does_not_dig() {
        let g = Cycloid { play_mm: 1e-9, ..reducer() };
        for crank in [0.0, 0.4, 2.0, 5.0] {
            let seen = crank * (1.0 + 1.0 / 15.0);
            for i in 0..16 {
                let t = crank / 15.0 + TAU * f64::from(i) / 16.0;
                let (on, d) = (g.flank(t), g.slope(t));
                let moves = [on[1] / 15.0 - 1.5 * seen.sin_(), -on[0] / 15.0 + 1.5 * seen.cos_()];
                assert!((moves[0] * d[1] - moves[1] * d[0]).abs() < 1e-9, "{i}: {moves:?} {d:?}");
            }
        }
    }

    /// Without play, by hand. Many output pins share like the sine of their place, so their forces add up to
    /// 4 T / (pi R), and each slides by the offset. The disc rolls about a pole at offset times lobes from its
    /// middle, through which the forces of all rollers pass: that gives lever and speed at each of them.
    #[test]
    fn friction_costs_what_the_formula_says() {
        let g = Cycloid { play_mm: 1e-9, outputs: 24, ..reducer() };
        let lost = |friction: f64| {
            let e = load(&Cycloid { friction: Some(friction), ..g.clone() }, &pa12(), 10.0).efficiency.unwrap();
            (1.0 / e - 1.0) * 10e3 / 15.0
        };
        let (rubs, balls) = (lost(0.1) - lost(0.0), lost(0.0));
        let pins = 0.1 * 1.5 * 4.0 * 10e3 / (PI * 27.0);
        let (k, r, z) = (1.5 * 16.0 / 40.0, 40.0, 15.0);
        let steps = 20_000;
        let (mut work, mut torque) = (0.0, 0.0);
        for i in 0..steps {
            let b = PI * (f64::from(i) + 0.5) / f64::from(steps);
            let s = (1.0 + k * k - 2.0 * k * b.cos_()).sqrt();
            // Lever of the force about the middle of the disc; the force grows with it.
            let lever = 1.5 * z * b.sin_() / s;
            // From the pole to the middle of the roller; its flank is 3 mm nearer.
            let pole = r * s;
            work += lever * (pole - 3.0).abs() / z;
            torque += lever * lever;
        }
        let rollers = 0.1 * 10e3 * work / torque;
        assert!((rubs / (pins + rollers) - 1.0).abs() < 0.03, "{rubs} {pins} {rollers}");
        assert!(balls > 0.0 && balls < 0.02 * 10e3 / 15.0, "{balls}");
    }

    /// What seals take is the same at every torque: at a tenth of it they cost ten times the share.
    #[test]
    fn seals_cost_most_when_little_is_asked() {
        let at =
            |torque: f64, drag_nm: f64| load(&Cycloid { friction: Some(0.1), drag_nm, ..reducer() }, &pa12(), torque).efficiency.unwrap();
        for torque in [1.0, 10.0] {
            let more = 1.0 / at(torque, 0.05) - 1.0 / at(torque, 0.0);
            assert!((more - 0.05 * 15.0 / torque).abs() < 1e-9, "{torque}: {more}");
        }
    }

    /// Twice the torque is an eighth of the life, near enough, when all contacts carry.
    #[test]
    fn bearings_live_by_the_cube() {
        let g = Cycloid { play_mm: 1e-9, bearing_n: Some(4300.0), ..reducer() };
        let (one, two) = (load(&g, &pa12(), 5.0), load(&g, &pa12(), 10.0));
        let (a, b) = (one.turns.unwrap(), two.turns.unwrap());
        assert!((a / b / 8.0 - 1.0).abs() < 1e-3, "{a} {b}");
        // At the hardest force all the time it would be the formula itself.
        let least = 1e6 * (4300.0 / two.bearing_n).powi_(3) / 16.0;
        assert!(b >= least && b < 2.0 * least, "{b} {least}");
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
