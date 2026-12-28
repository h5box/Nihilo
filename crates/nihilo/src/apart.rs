//! How a body comes apart in a picture: the order of its assembly backwards. Every part goes back along the way on which it was put, until it is
//! clear of all that was there before it, and one that was put together before leaves in one piece and comes apart outside.

use nihilo_ir::assembly::{AssemblySpec, Put, Step};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::Pose;

type V3 = [f64; 3];
/// The lowest and the highest corner of a part, millimetres.
pub type Ends = (V3, V3);

/// Between two parts that lay behind each other: a share of the length of the one that goes, a share of the width in which one hides the other,
/// and never less than that, mm.
const GAP: f64 = 0.15;
const HIDES: f64 = 0.4;
const LEAST_MM: f64 = 3.0;
/// Two that only touch beside the way do not hold each other back.
const BESIDE_MM: f64 = 0.05;

#[derive(Clone)]
struct Part {
    name: String,
    ends: Option<Ends>,
    /// How far it goes with the whole body, with the assembly in it, and so on, mm.
    out: Vec<V3>,
}

fn plus(a: V3, b: V3) -> V3 {
    [0, 1, 2].map(|i| a[i] + b[i])
}

/// The box around a turned box.
fn turned((low, high): Ends, by: &Pose) -> Ends {
    let corners = (0..8).map(|c| by.point([0, 1, 2].map(|i| if c >> i & 1 == 1 { high[i] } else { low[i] })));
    corners.fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(l, h), p| {
        ([0, 1, 2].map(|i| l[i].min(p[i])), [0, 1, 2].map(|i| h[i].max(p[i])))
    })
}

fn moved((low, high): Ends, by: V3) -> Ends {
    (plus(low, by), plus(high, by))
}

impl Part {
    fn gone(&self) -> Option<Ends> {
        Some(moved(self.ends?, self.out.iter().copied().fold([0.0; 3], plus)))
    }
}

fn along((axis, forwards): (usize, bool)) -> V3 {
    let mut out = [0.0; 3];
    out[axis] = if forwards { 1.0 } else { -1.0 };
    out
}

/// Where it came from at first, of length 1, and how it gets back there from its place: round every corner of its way, the last one first.
fn way(p: &Put) -> (V3, Vec<V3>) {
    let mut now = p.askew.unwrap_or_else(|| along(p.from));
    let mut back = Vec::new();
    for bend in p.bends.iter().rev() {
        back.push(now.map(|x| x * bend.mm));
        now = along(bend.from);
    }
    (now, back)
}

/// How far a box has to go along a way until one sees between it and another one that it would meet there; nothing if it does not.
fn clear(goes: Ends, stays: Ends, way: V3) -> Option<f64> {
    let main = (0..3).max_by(|&a, &b| way[a].abs().total_cmp(&way[b].abs()))?;
    let beside = |i: usize| goes.0[i] < stays.1[i] - BESIDE_MM && goes.1[i] > stays.0[i] + BESIDE_MM;
    // Along a slanted way it leaves sideways as well, sooner or later: only what lies straight before it counts.
    if (0..3).any(|i| i != main && !beside(i)) {
        return None;
    }
    let far = if way[main] > 0.0 { stays.1[main] - goes.0[main] } else { goes.1[main] - stays.0[main] };
    let wide = (0..3).filter(|i| *i != main).map(|i| goes.1[i].min(stays.1[i]) - goes.0[i].max(stays.0[i])).fold(f64::INFINITY, f64::min);
    let long = (goes.1[main] - goes.0[main]) * way[main].abs();
    (far > 0.0).then(|| far / way[main].abs() + (GAP * long).max(HIDES * wide).max(LEAST_MM))
}

fn parts(name: &str, all: &[AssemblySpec], ends: &dyn Fn(&str) -> Option<Ends>) -> Vec<Part> {
    let Some(i) = all.iter().position(|a| a.name == name) else {
        return vec![Part { name: name.into(), ends: ends(name), out: Vec::new() }];
    };
    let mut there: Vec<Part> = Vec::new();
    for p in all[i].steps.iter().filter_map(|s| if let Step::Put(p) = s { Some(p) } else { None }) {
        let own = parts(&p.what, &all[..i], ends);
        let (way, back) = way(p);
        let corner = back.iter().copied().fold([0.0; 3], plus);
        let placed: Vec<Vec<Part>> = p
            .places
            .iter()
            .map(|at| {
                let turn = |v: &V3| at.direction(*v);
                own.iter()
                    .map(|x| Part { name: x.name.clone(), ends: x.ends.map(|e| turned(e, at)), out: x.out.iter().map(turn).collect() })
                    .collect()
            })
            .collect();
        // All that one step puts goes equally far.
        let mut far = 0.0f64;
        for goes in placed.iter().flatten().filter_map(Part::gone) {
            let goes = moved(goes, corner);
            for stays in there.iter().filter_map(Part::gone) {
                far = far.max(clear(goes, stays, way).unwrap_or(0.0));
            }
        }
        let by = way.map(|w| w * far);
        there.extend(placed.into_iter().flatten().map(|mut x| {
            x.out.splice(0..0, back.iter().copied().chain([by]));
            x
        }));
    }
    there
}

/// For every solid of a body, in the order of [`crate::hits::solids_and_skins`], how far it goes, mm: with the whole assembly that it was put
/// into last, with the one in that, and so on. `ends`: how large a solid is.
pub fn ways(name: &str, all: &[AssemblySpec], ends: &dyn Fn(&str) -> Option<Ends>) -> Vec<Vec<V3>> {
    parts(name, all, ends)
        .into_iter()
        .map(|mut x| {
            while x.out.last().is_some_and(|v| v.iter().all(|x| x.powi_(2) == 0.0)) {
                x.out.pop();
            }
            x.out
        })
        .collect()
}

/// The same for all that is no piece of the device, seen from the first piece of that, which stays where it is. None if there is no piece of it.
pub fn ways_from(
    device: &dyn Fn(&str) -> bool,
    name: &str,
    all: &[AssemblySpec],
    ends: &dyn Fn(&str) -> Option<Ends>,
) -> Option<Vec<Vec<V3>>> {
    let parts = parts(name, all, ends);
    let still = parts.iter().find(|p| device(&p.name))?.out.clone();
    let less = |p: &Part| {
        let of = |v: &[V3], i: usize| v.get(i).copied().unwrap_or_default();
        (0..p.out.len().max(still.len())).map(|i| plus(of(&p.out, i), of(&still, i).map(|x| -x))).collect()
    };
    Some(parts.iter().filter(|p| !device(&p.name)).map(less).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::assembly::Fast;

    fn put(what: &str, at_z: f64, up: bool) -> Step {
        let pose = Pose { at_mm: [0.0, 0.0, at_z], ..Pose::default() };
        Step::Put(Put {
            name: what.into(),
            what: what.into(),
            device: false,
            places: vec![pose],
            from: (2, up),
            askew: None,
            bends: Vec::new(),
            swung: None,
            tilted: false,
            fast: Fast::Loose,
            span: None,
        })
    }

    fn assembly(name: &str, steps: Vec<Step>) -> AssemblySpec {
        AssemblySpec { name: name.into(), brief: String::new(), steps, skin: None, span: None }
    }

    /// A motor in a tube, a fan on the motor, a grille over all: on one axis, and nothing is in anything else afterwards.
    #[test]
    fn what_stands_on_one_axis_comes_apart_along_it() {
        let ends = |name: &str| {
            let (wide, high) = match name {
                "Tube" => (40.0, 60.0),
                "Motor" => (20.0, 30.0),
                "Fan" => (36.0, 10.0),
                "Grille" => (40.0, 4.0),
                _ => return None,
            };
            Some(([-wide / 2.0, -wide / 2.0, 0.0], [wide / 2.0, wide / 2.0, high]))
        };
        let all = [
            assembly("Drive", vec![put("Motor", 0.0, true), put("Fan", 25.0, true)]),
            assembly("Blower", vec![put("Tube", 0.0, true), put("Drive", 10.0, true), put("Grille", 58.0, true)]),
        ];
        let out = ways("Blower", &all, &ends);
        let total: Vec<f64> = out.iter().map(|o| o.iter().map(|v| v[2]).sum()).collect();
        assert!(out.iter().flatten().all(|v| v[0] == 0.0 && v[1] == 0.0), "{out:?}");
        // The tube stays, the drive leaves it as one and parts outside, the grille is above everything.
        assert_eq!((out[0].len(), out[1].len(), out[2].len(), out[3].len()), (0, 1, 2, 1));
        assert_eq!(out[1][0], out[2][0]);
        let at = [0.0, 10.0, 35.0, 58.0];
        let high = [60.0, 30.0, 10.0, 4.0];
        for i in 1..4 {
            assert!(at[i] + total[i] >= at[i - 1] + total[i - 1] + high[i - 1] + LEAST_MM - 1e-9, "{i}: {total:?}");
        }
    }

    /// What was put from below goes back below, and what lies beside the way holds nobody back.
    #[test]
    fn each_goes_back_to_where_it_came_from() {
        let ends = |name: &str| match name {
            "Plate" => Some(([-50.0, -50.0, 0.0], [50.0, 50.0, 5.0])),
            "Foot" => Some(([-5.0, -5.0, -10.0], [5.0, 5.0, 0.0])),
            _ => Some(([60.0, -5.0, 0.0], [70.0, 5.0, 5.0])),
        };
        let all = [assembly("Table", vec![put("Plate", 0.0, true), put("Foot", 2.0, false), put("Beside", 0.0, true)])];
        let out = ways("Table", &all, &ends);
        assert_eq!((&out[0], &out[2]), (&vec![], &vec![]));
        assert_eq!(out[1], [[0.0, 0.0, -(2.0 + HIDES * 10.0)]]);
    }

    /// `from y then z 8mm`: the last 8 mm go down, so it is lifted by them before it leaves along y, clear of the wall that is there.
    #[test]
    fn round_a_corner_it_goes_back_round_the_corner() {
        use nihilo_ir::assembly::Bend;
        let ends = |name: &str| match name {
            "Tray" => Some(([0.0, 0.0, 0.0], [50.0, 50.0, 8.0])),
            _ => Some(([0.0, 0.0, 0.0], [40.0, 40.0, 5.0])),
        };
        let mut last = put("Board", 1.0, true);
        let Step::Put(p) = &mut last else { unreachable!() };
        p.bends = vec![Bend { from: (1, true), mm: 8.0 }];
        // Something above, which it does not go through.
        let all = [assembly("Whole", vec![put("Tray", 0.0, true), put("Tray", 20.0, true), last])];
        let out = ways("Whole", &all, &ends);
        assert_eq!(out[2], [[0.0, 0.0, 8.0]], "lifted it is above the tray and below the other, and no one is in its way");
        let Step::Put(p) = &mut all.clone()[0].steps[2] else { unreachable!() };
        p.bends[0].mm = 4.0;
        let low = [assembly("Whole", vec![put("Tray", 0.0, true), put("Tray", 20.0, true), Step::Put(p.clone())])];
        let out = ways("Whole", &low, &ends);
        assert_eq!((out[2].len(), out[2][0]), (2, [0.0, 0.0, 4.0]));
        assert!(out[2][1][1] > 50.0 && out[2][1][0] == 0.0 && out[2][1][2] == 0.0, "{out:?}");
    }

    /// A board that is put into a case from above stays, and so the case goes down and its cover up.
    #[test]
    fn a_case_leaves_its_board() {
        let ends = |name: &str| match name {
            "Case" => Some(([0.0, 0.0, 0.0], [50.0, 50.0, 20.0])),
            "Lamp.board" => Some(([0.0, 0.0, 0.0], [40.0, 40.0, 5.0])),
            _ => Some(([0.0, 0.0, 0.0], [50.0, 50.0, 2.0])),
        };
        let all = [assembly("Whole", vec![put("Case", 0.0, true), put("Lamp.board", 3.0, true), put("Cover", 20.0, true)])];
        let out = ways_from(&|n| n == "Lamp.board", "Whole", &all, &ends).unwrap();
        let sum = |i: usize| out[i].iter().map(|v| v[2]).sum::<f64>();
        assert_eq!((out.len(), sum(0)), (2, -(17.0 + HIDES * 40.0)));
        assert!(20.0 + sum(1) >= 3.0 + 5.0 + LEAST_MM - 1e-9, "{out:?}");
        assert!(ways_from(&|_| false, "Whole", &all, &ends).is_none());
    }
}
