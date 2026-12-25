//! Cycloidal gears: discs with rounded lobes roll inside a ring of pins, driven by an eccentric
//! crank, and pins through holes in the discs take their slow turning out.
//!
//! One set of numbers gives the shapes of all that touch, so that they fit each other. Lengths
//! are millimetres. The height 0 is the floor of the ring, z points to the output.

use crate::Span;
use crate::math::Exact as _;
use crate::solid::{Form, Loop, Outline, Piece, Pose, Work};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cycloid {
    pub name: String,
    /// Of a disc. The ring has one roller more; so many turns of the crank make one of the output.
    pub lobes: u32,
    /// Steel pins that stand in the wall of the ring.
    pub roller_mm: f64,
    pub roller_length_mm: f64,
    /// Diameter of the circle on which their middles stand.
    pub ring_mm: f64,
    /// How far the middle of a disc is from the axis.
    pub offset_mm: f64,
    pub discs: u32,
    pub thick_mm: f64,
    /// Below, between and above the discs.
    pub gap_mm: f64,
    /// Bore, outer diameter and width of the bearing in the middle of each disc.
    pub bearing_mm: [f64; 3],
    /// Its basic dynamic load rating.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bearing_n: Option<f64>,
    pub outputs: u32,
    pub output_mm: f64,
    pub output_length_mm: f64,
    pub output_ring_mm: f64,
    /// Screws that hold the crank together: count, hole, diameter of their circle.
    pub screws: Option<(u32, f64, f64)>,
    /// By which a disc is smaller all around than one that touches every roller, and its holes wider.
    pub play_mm: f64,
    /// What the output has to hold, newton metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub torque_nm: Option<f64>,
    /// Where discs slide on rollers and output pins, or these in their seats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friction: Option<f64>,
    /// What turns the crank without a load: seals and grease, Nm.
    #[serde(default)]
    pub drag_nm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// The parts that a gear gives shape to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GearPart {
    /// All discs are equal.
    Disc,
    /// The room for the discs and the seats of the rollers, cut into a housing.
    Ring,
    /// The eccentric at the motor.
    Crank,
    /// The second eccentric: a crank of one piece would let no bearing pass.
    Cap,
    /// The seats of the pins, cut into what turns slowly.
    Output,
}

/// How far the arcs of an outline lie from the true curve: a hundredth of what a printer resolves.
const ERROR_MM: f64 = 0.001;
/// What the inner ring of a bearing leans on is wider than its bore by this on each side.
const SHOULDER_MM: f64 = 1.5;

impl Cycloid {
    fn ring(&self) -> f64 {
        self.ring_mm / 2.0
    }

    pub fn rollers(&self) -> u32 {
        self.lobes + 1
    }

    /// Of the room for the discs.
    pub fn depth_mm(&self) -> f64 {
        let n = f64::from(self.discs);
        n * self.thick_mm + (n + 1.0) * self.gap_mm
    }

    /// Lowest height of a disc, the first being 0.
    pub fn disc_at_mm(&self, disc: u32) -> f64 {
        self.gap_mm + f64::from(disc) * (self.thick_mm + self.gap_mm)
    }

    /// Radius of the wall behind the rollers: the lobes pass it with half a gap.
    pub fn wall_mm(&self) -> f64 {
        self.ring() + 2.0 * self.offset_mm - self.roller_mm / 2.0 + self.gap_mm / 2.0
    }

    /// How deep a roller stands in the floor of the ring, and an output pin in its carrier.
    pub fn seats_mm(&self) -> [f64; 2] {
        [self.roller_length_mm - self.depth_mm(), self.output_length_mm - (self.depth_mm() - self.gap_mm)]
    }

    /// Of a hole in the disc through which an output pin goes.
    pub fn window_mm(&self) -> f64 {
        self.output_mm + 2.0 * (self.offset_mm + self.play_mm)
    }

    /// Middle of a roller as the disc sees it, with the angle of the crank `lobes` times `t`,
    /// and the first and second derivative.
    fn path(&self, t: f64) -> [[f64; 2]; 3] {
        let (r, e, n) = (self.ring(), self.offset_mm, f64::from(self.rollers()));
        let ((s, c), (sn, cn)) = (t.sin_cos_(), (n * t).sin_cos_());
        [[r * c - e * cn, r * s - e * sn], [-r * s + e * n * sn, r * c - e * n * cn], [-r * c + e * n * n * cn, -r * s + e * n * n * sn]]
    }

    /// The flank of a disc: as far inside of the path of the rollers as they and the play are wide.
    pub fn flank(&self, t: f64) -> [f64; 2] {
        let [p, d, _] = self.path(t);
        let (l, in_by) = (d[0].hypot_(d[1]), self.roller_mm / 2.0 + self.play_mm);
        [p[0] - in_by * d[1] / l, p[1] + in_by * d[0] / l]
    }

    /// Direction of the flank there, counter-clockwise around the disc.
    pub fn slope(&self, t: f64) -> [f64; 2] {
        let [_, d, _] = self.path(t);
        d.map(|v| v / d[0].hypot_(d[1]))
    }

    /// One over the radius of the flank at `t`, positive where it is round like a lobe.
    pub fn curvature(&self, t: f64) -> f64 {
        let k = self.path_curvature(t);
        k / (1.0 - k * (self.roller_mm / 2.0 + self.play_mm))
    }

    fn path_curvature(&self, t: f64) -> f64 {
        let [_, d, dd] = self.path(t);
        (d[0] * dd[1] - d[1] * dd[0]) / d[0].hypot_(d[1]).powi_(3)
    }

    /// The smallest radius of the lobes along the path of the rollers. Rollers wider than twice
    /// this would have to cut into the flank.
    pub fn sharpest_mm(&self) -> f64 {
        // The path repeats itself with every lobe and is the same from both sides.
        let most = (0..=2000).map(|i| self.path_curvature(PI / f64::from(self.lobes) * f64::from(i) / 2000.0));
        1.0 / most.fold(f64::MIN_POSITIVE, f64::max)
    }

    /// The flank as arcs, each through three points of the true curve.
    pub fn outline(&self) -> Loop {
        let mut each = 4;
        while each < 64 && self.error(each) > ERROR_MM {
            each += 2;
        }
        let at = |i: u32| self.flank(TAU * f64::from(i % (2 * each * self.lobes)) / f64::from(2 * each * self.lobes));
        let piece = |i: u32| Piece { to: at(2 * i + 2), via: Some(at(2 * i + 1)) };
        Loop::Path { start: at(0), pieces: (0..each * self.lobes).map(piece).collect() }
    }

    /// The largest distance of the curve from so many arcs for each lobe.
    fn error(&self, each: u32) -> f64 {
        let step = TAU / f64::from(self.lobes * each);
        let one = |i: u32| {
            let on = |part: f64| self.flank(step * (f64::from(i) + part));
            let (centre, radius) = circle(on(0.0), on(0.5), on(1.0));
            [0.25, 0.75].map(|p| ((on(p)[0] - centre[0]).hypot_(on(p)[1] - centre[1]) - radius).abs()).into_iter().fold(0.0, f64::max)
        };
        (0..each).map(one).fold(0.0, f64::max)
    }

    /// What keeps it from turning or from being put together, and what to do about it.
    pub fn problem(&self) -> Option<(String, String)> {
        let r = self.roller_mm / 2.0;
        let (out, window) = (self.output_ring_mm / 2.0, self.window_mm() / 2.0);
        let root = self.ring() - self.offset_mm - r - self.play_mm;
        let [bore, outer, width] = self.bearing_mm;
        let apart = |count: u32, across: f64| across * (PI / f64::from(count)).sin_();
        let say = |what: String, help: String| Some((what, help));
        if self.lobes < 3 || !(1..=2).contains(&self.discs) || self.outputs < 3 {
            return say("needs three lobes, three output pins and one or two discs at least".into(), "more of them share the load".into());
        }
        let shortest = self.offset_mm * f64::from(self.rollers());
        if shortest >= self.ring() {
            let most = self.ring() / f64::from(self.rollers());
            return say(
                "has lobes with loops in them".into(),
                format!("an offset below {most:.2} mm, better {:.2} mm, or a wider ring", 0.7 * most),
            );
        }
        let sharp = self.sharpest_mm();
        if r + self.play_mm >= sharp {
            return say(
                "has rollers that cut into the lobes".into(),
                format!("make them thinner than {:.2} mm, or the offset smaller", 2.0 * sharp),
            );
        }
        let free = apart(self.rollers(), self.ring_mm) - self.roller_mm;
        if free <= 0.0 {
            return say("has rollers that touch each other".into(), "fewer lobes, thinner rollers or a wider ring".into());
        }
        if self.wall_mm() > self.ring() + r / 2.0 {
            return say(
                "has rollers that the wall of the ring does not hold".into(),
                format!(
                    "the lobes need the room behind them: make the offset smaller than {:.2} mm, or the rollers thicker",
                    (1.5 * r - self.gap_mm / 2.0) / 2.0
                ),
            );
        }
        if out + window >= root {
            return say(
                "has holes for the output pins that break through the lobes".into(),
                format!("put the pins on a circle below {:.1} mm", 2.0 * (root - window)),
            );
        }
        if out - window <= outer / 2.0 {
            return say(
                "has holes for the output pins that break into the bearing".into(),
                format!("put the pins on a circle above {:.1} mm, or take a smaller bearing", outer + 2.0 * window),
            );
        }
        if apart(self.outputs, self.output_ring_mm) <= 2.0 * window {
            return say("has holes for the output pins that run into each other".into(), "fewer or thinner pins".into());
        }
        if width > self.thick_mm {
            return say("has bearings wider than its discs".into(), format!("make the discs {width} mm thick or more"));
        }
        if self.seats_mm().iter().any(|s| *s <= 0.0) {
            let least = self.depth_mm();
            return say(
                "has pins that end before they are held".into(),
                format!(
                    "the discs with their gaps are {least:.1} mm high; make rollers and output pins longer, by their own thickness for a firm seat"
                ),
            );
        }
        if let Some((count, hole, _)) = self.screws {
            let room = |across: f64| {
                let one = |i: u32| {
                    let at = screw(i, count, across);
                    bore / 2.0 - hole / 2.0 - (at[0].abs() + self.offset_mm).hypot_(at[1])
                };
                (0..count).map(one).fold(f64::INFINITY, f64::min)
            };
            if self.screws.is_some_and(|s| room(s.2) <= 0.0) {
                let fits = (1..=1000).map(|i| f64::from(i) * bore / 1000.0).take_while(|d| room(*d) > 0.0).last().unwrap_or(0.0);
                return say(
                    "has screws that break out of the crank".into(),
                    format!("put them on a circle below {fits:.1} mm, or take a wider bearing"),
                );
            }
        }
        // The second disc stands half a turn of the crank ahead, which is half a lobe. The same part
        // fits there if turning it by some of its holes makes up for that.
        if self.discs == 2 && !lcm(self.lobes, self.outputs).is_multiple_of(2 * self.lobes) {
            return say(
                format!("would need two different discs with {} lobes and {} output pins", self.lobes, self.outputs),
                "take an even number of output pins and an odd number of lobes, and all discs are equal".into(),
            );
        }
        None
    }

    /// How a disc stands when the crank has turned by `crank` (radians), without load.
    pub fn disc_pose(&self, disc: u32, crank: f64) -> Pose {
        let ahead = if disc == 1 { PI } else { 0.0 };
        let (s, c) = (crank + ahead).sin_cos_();
        // As built the holes of the discs stand behind each other, so the second is turned by whole holes.
        let hole = TAU / f64::from(self.outputs);
        let behind = PI / f64::from(self.lobes);
        let lobe = TAU / f64::from(self.lobes);
        let holes = (0..self.outputs).map(|k| f64::from(k) * hole).find(|a| {
            let left = (a + behind).rem_euclid(lobe);
            left.min(lobe - left) < 1e-9
        });
        let turn = if disc == 1 { holes.unwrap_or(0.0) } else { 0.0 } - crank / f64::from(self.lobes);
        Pose::at(self.offset_mm * c, self.offset_mm * s, self.disc_at_mm(disc)).turned([0.0, 0.0, 1.0], turn.to_degrees())
    }

    /// Features of one of its parts by name. `behind` is how much material lies below the
    /// height 0, for screws that go on through it.
    pub fn features(&self, part: GearPart, behind: f64) -> Vec<(&'static str, Work)> {
        let cylinder = |across: f64, height: f64| Form::Cylinder { radius: across / 2.0, height };
        let (thick, gap, e) = (self.thick_mm, self.gap_mm, self.offset_mm);
        let [bore, outer, width] = self.bearing_mm;
        // Below the bearing a lip holds it in the disc, and a shoulder in the same height carries its inner ring.
        let lip = thick - width;
        let shoulder = bore + 2.0 * SHOULDER_MM;
        let add = |form, places| Work::Add { form, places };
        let cut = |form, places| Work::Cut { form, places };
        let at = |x: f64, z: f64| vec![Pose::at(x, 0.0, z)];
        let ring = |count: u32, across: f64, z: f64| {
            let one = |i: u32| {
                let (s, c) = (TAU * f64::from(i) / f64::from(count)).sin_cos_();
                Pose::at(across / 2.0 * c, across / 2.0 * s, z)
            };
            (0..count).map(one).collect::<Vec<_>>()
        };
        // Through the end faces, not up to them.
        const OVER: f64 = 1.0;
        let screws = |low: f64, high: f64| {
            let (count, hole, across) = self.screws?;
            let places = (0..count).map(|i| screw(i, count, across)).map(|[x, y]| Pose::at(x, y, low)).collect();
            Some(("screws", cut(cylinder(hole, high - low + OVER), places)))
        };
        match part {
            GearPart::Disc => {
                let lobes = Form::Prism { outline: Outline::from(self.outline()), height: thick };
                let mut all = vec![("lobes", add(lobes, at(0.0, 0.0))), ("seat", cut(cylinder(outer, width), at(0.0, lip)))];
                if lip > 0.0 {
                    // Clear of the shoulder, and of the shield of the bearing.
                    all.push(("eye", cut(cylinder((shoulder + outer) / 2.0, thick), at(0.0, 0.0))));
                }
                all.push(("windows", cut(cylinder(self.window_mm(), thick), ring(self.outputs, self.output_ring_mm, 0.0))));
                all
            }
            GearPart::Ring => {
                let [floor, _] = self.seats_mm();
                let room = cut(cylinder(2.0 * self.wall_mm(), self.depth_mm()), at(0.0, -self.depth_mm()));
                let seats =
                    cut(cylinder(self.roller_mm, self.roller_length_mm), ring(self.rollers(), self.ring_mm, -self.depth_mm() - floor));
                vec![("room", room), ("rollers", seats)]
            }
            GearPart::Crank => {
                let low = gap + lip;
                let mut all =
                    vec![("shoulder", add(cylinder(shoulder, low), at(e, 0.0))), ("eccentric", add(cylinder(bore, width), at(e, low)))];
                all.extend(screws(-behind, low + width));
                all
            }
            GearPart::Cap => {
                // The foot leans on the bearing below, clear of its outer ring; the shoulder above it
                // carries the other one, and takes half the gap where the disc has no lip for it.
                let low = if lip > 0.0 { gap } else { gap / 2.0 };
                let high = gap + lip;
                let mut all = vec![
                    ("foot", add(cylinder(shoulder, low), at(e, 0.0))),
                    ("shoulder", add(cylinder(shoulder, high - low), at(-e, low))),
                    ("eccentric", add(cylinder(bore, width), at(-e, high))),
                ];
                all.extend(screws(0.0, high + width));
                all
            }
            GearPart::Output => {
                let [_, seat] = self.seats_mm();
                vec![("pins", cut(cylinder(self.output_mm, seat), ring(self.outputs, self.output_ring_mm, -seat)))]
            }
        }
    }
}

/// Middle of a screw of the crank. The first one stands half a step from the direction of the
/// eccentric, where there is more around it.
fn screw(i: u32, count: u32, across: f64) -> [f64; 2] {
    let (s, c) = (TAU * (f64::from(i) + 0.5) / f64::from(count)).sin_cos_();
    [across / 2.0 * c, across / 2.0 * s]
}

fn lcm(a: u32, b: u32) -> u32 {
    let (mut x, mut y) = (a, b);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    a / x * b
}

/// Middle and radius of the circle through three points.
fn circle(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> ([f64; 2], f64) {
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    let d = 2.0 * (u[0] * v[1] - u[1] * v[0]);
    let (uu, vv) = (u[0] * u[0] + u[1] * u[1], v[0] * v[0] + v[1] * v[1]);
    let m = [(v[1] * uu - u[1] * vv) / d, (u[0] * vv - v[0] * uu) / d];
    ([a[0] + m[0], a[1] + m[1]], m[0].hypot_(m[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reducer() -> Cycloid {
        Cycloid {
            name: "Reducer".into(),
            lobes: 15,
            roller_mm: 6.0,
            roller_length_mm: 26.0,
            ring_mm: 80.0,
            offset_mm: 1.5,
            discs: 2,
            thick_mm: 8.0,
            gap_mm: 1.0,
            bearing_mm: [25.0, 37.0, 7.0],
            bearing_n: None,
            outputs: 6,
            output_mm: 6.0,
            output_length_mm: 26.0,
            output_ring_mm: 54.0,
            screws: Some((3, 3.4, 14.0)),
            play_mm: 0.1,
            torque_nm: None,
            friction: None,
            drag_nm: 0.0,
            span: None,
        }
    }

    /// How far a point is from a line of arcs.
    fn distance(l: &Loop, p: [f64; 2]) -> f64 {
        let Loop::Path { start, pieces } = l else { panic!("a path") };
        let mut from = *start;
        let mut least = f64::INFINITY;
        for piece in pieces {
            let (centre, radius) = circle(from, piece.via.unwrap(), piece.to);
            let d = [p[0] - centre[0], p[1] - centre[1]];
            let l = d[0].hypot_(d[1]);
            let on = [centre[0] + d[0] / l * radius, centre[1] + d[1] / l * radius];
            let chord = (piece.to[0] - from[0]).hypot_(piece.to[1] - from[1]);
            let far = (on[0] - from[0]).hypot_(on[1] - from[1]).max((on[0] - piece.to[0]).hypot_(on[1] - piece.to[1]));
            let ends = (p[0] - from[0]).hypot_(p[1] - from[1]);
            least = least.min(if far <= chord { (l - radius).abs() } else { ends });
            from = piece.to;
        }
        least
    }

    /// The law of the gear: however the crank stands, every roller is as far from the disc as
    /// it is thick, and the play.
    #[test]
    fn every_roller_touches_at_every_angle() {
        let g = reducer();
        assert_eq!(g.problem(), None);
        let flank = g.outline();
        for step in 0..60 {
            let crank = 0.37 + f64::from(step) * TAU / 7.3;
            for disc in 0..2 {
                let pose = g.disc_pose(disc, crank);
                let back = Pose { at_mm: [0.0; 3], quat: [pose.quat[0], -pose.quat[1], -pose.quat[2], -pose.quat[3]] };
                for i in 0..g.rollers() {
                    let (s, c) = (TAU * f64::from(i) / f64::from(g.rollers())).sin_cos_();
                    let seen = back.direction([40.0 * c - pose.at_mm[0], 40.0 * s - pose.at_mm[1], 0.0]);
                    let gap = distance(&flank, [seen[0], seen[1]]) - 3.0;
                    assert!((gap - 0.1).abs() < 0.002, "roller {i}, disc {disc}, {crank}: {gap}");
                }
            }
        }
    }

    /// Against the circles through three neighbouring points, for flank and path.
    #[test]
    fn curvature_is_that_of_the_curve() {
        let g = reducer();
        for i in 0..100 {
            let t = f64::from(i) * 0.0123;
            let d = 1e-4;
            let (a, b, c) = (g.flank(t - d), g.flank(t), g.flank(t + d));
            let side = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
            let by_points = side.signum() / circle(a, b, c).1;
            assert!((g.curvature(t) - by_points).abs() < 2e-4 * by_points.abs().max(0.05), "{t}: {} {by_points}", g.curvature(t));
        }
    }

    #[test]
    fn what_cannot_turn_is_refused() {
        let wrong = |change: fn(&mut Cycloid), what: &str| {
            let mut g = reducer();
            change(&mut g);
            let said = g.problem().map(|p| p.0).unwrap_or_default();
            assert!(said.contains(what), "{said:?} instead of {what:?}");
        };
        wrong(|g| g.lobes = 2, "three lobes");
        wrong(|g| g.offset_mm = 2.6, "loops");
        wrong(|g| (g.offset_mm, g.roller_mm) = (2.2, 12.0), "cut into the lobes");
        wrong(|g| (g.offset_mm, g.roller_mm, g.play_mm) = (0.1, 15.8, 0.01), "touch each other");
        wrong(|g| g.roller_mm = 3.5, "does not hold");
        wrong(|g| g.output_ring_mm = 64.0, "break through the lobes");
        wrong(|g| g.output_ring_mm = 44.0, "into the bearing");
        wrong(|g| g.outputs = 24, "into each other");
        wrong(|g| g.bearing_mm[2] = 9.0, "wider than its discs");
        wrong(|g| g.output_length_mm = 17.0, "before they are held");
        wrong(|g| g.screws = Some((3, 3.4, 20.0)), "out of the crank");
        wrong(|g| g.outputs = 5, "two different discs");
    }
}
