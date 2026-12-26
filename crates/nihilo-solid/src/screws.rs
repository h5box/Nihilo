//! What the screws hold that a solid is held by.
//!
//! The solid is taken to be stiff and all screws to be alike: a force is shared evenly, a moment
//! by how far each is from the middle of them all. That is how joints are reckoned by hand, and it is on
//! the safe side, because the faces that are pressed together help.

use crate::fem::V;
use crate::rays::{add, cross, dot, length, scale, sub};
use nihilo_ir::solid::{Form, Material, Screwed, SolidSpec, Work};
use serde::{Deserialize, Serialize};

/// Tensile strength of the class, MPa, and how much of it counts across the thread: ISO 898-1 and ISO 3506-1,
/// EN 1993-1-8 table 3.4 and EN 1993-1-4. For 12.9, which these leave out, that of 10.9.
fn class(name: &str) -> Option<(f64, f64)> {
    Some(match name {
        "8.8" => (800.0, 0.6),
        "10.9" => (1000.0, 0.5),
        "12.9" => (1200.0, 0.5),
        "A2-70" => (700.0, 0.5),
        _ => return None,
    })
}

/// In table 3.4 of EN 1993-1-8, of what a thread holds along it.
const ALONG: f64 = 0.9;
/// How much more both together may be used: the same table.
const TOGETHER: f64 = 1.4;
/// Shear after von Mises, as a part of the strength.
const SHEAR: f64 = 0.577;

/// What gives way first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Weakest {
    /// The screw itself.
    Screw,
    /// The thread that it is turned into.
    Thread,
    /// The wall of its hole.
    Hole,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScrewsHold {
    pub load: String,
    pub on: String,
    /// So many times the load is what the weakest of them gives way at.
    pub safety: f64,
    pub weakest: Weakest,
    /// The most that pulls one of them, and the most that pushes one across, newtons.
    pub along_n: f64,
    pub across_n: f64,
}

/// A force in newtons and the point at which it acts, with a moment in newton millimetres.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pull {
    pub force: V,
    pub at: V,
    pub moment: V,
}

/// Places of screws and the direction in which they all point.
struct Pattern {
    places: Vec<V>,
    middle: V,
    way: V,
}

impl Pattern {
    fn new(places: Vec<V>, way: V) -> Pattern {
        let middle = scale(places.iter().fold([0.0; 3], |a, b| add(a, *b)), 1.0 / places.len() as f64);
        // Where along itself a screw begins is of no matter.
        let places = places.iter().map(|p| sub(*p, middle)).map(|p| sub(p, scale(way, dot(p, way)))).collect();
        Pattern { places, middle, way }
    }

    /// The force along each screw, negative where it presses, and the one across. `None` when they
    /// cannot hold it: one screw turns, a single row tips.
    fn share(&self, pulls: &[Pull]) -> Option<Vec<(f64, V)>> {
        let mut force = [0.0; 3];
        let mut moment = [0.0; 3];
        for p in pulls {
            force = add(force, p.force);
            moment = add(moment, add(p.moment, cross(sub(p.at, self.middle), p.force)));
        }
        let n = self.places.len() as f64;
        let along = dot(force, self.way);
        let across = scale(sub(force, scale(self.way, along)), 1.0 / n);
        let twist = dot(moment, self.way);
        let tip = sub(moment, scale(self.way, twist));
        // Two directions across the screws, and how far these are spread along each.
        let u = {
            let least = (0..3).min_by(|a, b| self.way[*a].abs().total_cmp(&self.way[*b].abs()))?;
            let mut axis = [0.0; 3];
            axis[least] = 1.0;
            let c = cross(self.way, axis);
            scale(c, 1.0 / length(c))
        };
        let v = cross(self.way, u);
        let spread = |a: V, b: V| self.places.iter().map(|p| dot(*p, a) * dot(*p, b)).sum::<f64>();
        let (uu, vv, uv) = (spread(u, u), spread(v, v), spread(u, v));
        let around = uu + vv;
        // So little is only rounding.
        let nothing = |m: f64| m <= length(force) * 0.01 + length(moment) * 1e-3;
        let twisted = if around > 1e-6 {
            twist / around
        } else if nothing(twist.abs()) {
            0.0
        } else {
            return None;
        };
        // A pull t at p gives the moment p x way t. With t = g . p that is `tip` for one g only.
        let (a, b) = (dot(tip, u), dot(tip, v));
        let whole = uu * vv - uv * uv;
        let g = if whole > 1e-6 * around * around {
            // u x way = -v and v x way = u.
            [(-b * vv - a * uv) / whole, (a * uu + b * uv) / whole]
        } else if nothing(length(tip)) {
            [0.0, 0.0]
        } else {
            return None;
        };
        let one = |p: &V| {
            let t = along / n + g[0] * dot(*p, u) + g[1] * dot(*p, v);
            (t, add(across, scale(cross(self.way, *p), twisted)))
        };
        Some(self.places.iter().map(one).collect())
    }
}

/// `Err` says why nothing can be said.
pub(crate) fn hold(spec: &SolidSpec, s: &Screwed, load: &str, pulls: &[Pull]) -> Result<ScrewsHold, (String, String)> {
    let no = |what: String, help: &str| Err((what, help.to_string()));
    let feature = spec.features.iter().find(|f| f.name == s.on);
    let Some(Work::Cut { form, places }) = feature.map(|f| &f.work) else {
        return no(format!("is held at {} by screws, which is no hole", s.on), "name a `hole` that is in the solid");
    };
    let (across, deep) = match form {
        Form::Cylinder { radius, height } => (2.0 * radius, *height),
        // Behind the head.
        Form::Turned { outline } => match &outline.outer {
            nihilo_ir::solid::Loop::Path { pieces, .. } => {
                let high = pieces.iter().map(|p| p.to[1]).fold(0.0, f64::max);
                let hole = pieces.iter().filter(|p| p.to[1] > high - 1e-9).map(|p| p.to[0]).fold(0.0, f64::max);
                let head = pieces.iter().filter(|p| p.to[0] > hole + 1e-9).map(|p| p.to[1]).fold(0.0, f64::max);
                (2.0 * hole, high - head)
            }
            nihilo_ir::solid::Loop::Circle { .. } => return no(format!("is held at {}, which is no hole", s.on), "name a `hole`"),
        },
        _ => return no(format!("is held at {} by screws, which is no round hole", s.on), "name a `hole` that is in the solid"),
    };
    let Some(thread) = s.thread() else {
        return no(format!("is held by screws M{}, which are not known", s.wide_mm), "take one from M2 to M12");
    };
    if s.into.is_none() && across < thread.wide_mm - 1e-9 {
        return no(format!("has holes of {across} mm at {} for screws M{}", s.on, thread.wide_mm), "make the holes wider than the screws");
    }
    let (Some((strength, sheared)), Some(own)) = (class(&s.class), Material::named(&spec.material)) else {
        return no(format!("is held by screws of the class {}", s.class), "the classes are 8.8, 10.9, 12.9 and A2-70");
    };
    if let Some(soft) = [Some(own), s.into.as_deref().and_then(Material::named)].into_iter().flatten().find(Material::is_soft) {
        return no(
            format!("is held at {} by screws in {}, which gives way like rubber", s.on, soft.name),
            "let them pull on something stiff",
        );
    }
    let way = places[0].direction([0.0, 0.0, 1.0]);
    if places.iter().any(|p| dot(p.direction([0.0, 0.0, 1.0]), way).abs() < 0.9999) {
        return no(format!("is held at {} by screws that do not all point the same way", s.on), "make a feature for each direction");
    }
    let pattern = Pattern::new(places.iter().map(|p| p.at_mm).collect(), way);
    let Some(each) = pattern.share(pulls) else {
        let what = format!("is held by screws at {} that alone do not keep it from turning under {load}", s.on);
        return no(what, "one screw lets it turn and a row lets it tip: put them on a ring or a grid");
    };
    let screw = [sheared * strength * thread.area_mm2(), ALONG * strength * thread.area_mm2()];
    let turned = s.into.as_deref().and_then(Material::named).map(|m| (SHEAR * m.strength_mpa * thread.flank_mm2(s.deep_mm)).max(1e-9));
    let wall = own.strength_mpa * thread.wide_mm * deep;
    let mut out =
        ScrewsHold { load: load.into(), on: s.on.clone(), safety: f64::INFINITY, weakest: Weakest::Screw, along_n: 0.0, across_n: 0.0 };
    for (along, across) in each {
        // On which side the other part lies nobody has said, so what presses counts as if it pulled.
        let (along, across) = (along.abs(), length(across));
        out.along_n = out.along_n.max(along);
        out.across_n = out.across_n.max(across);
        let own = (across / screw[0] + along / (TOGETHER * screw[1])).max(along / screw[1]);
        let thread = turned.map_or(0.0, |t| along / t);
        for (used, weakest) in [(own, Weakest::Screw), (thread, Weakest::Thread), (across / wall, Weakest::Hole)] {
            if used * out.safety > 1.0 {
                (out.safety, out.weakest) = (1.0 / used, weakest);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::math::Exact as _;
    use nihilo_ir::solid::Pose;

    fn ring(n: u32, radius: f64, way: Pose) -> Pattern {
        let place = |i: u32| {
            let (s, c) = (std::f64::consts::TAU * f64::from(i) / f64::from(n) + 0.3).sin_cos_();
            way.point([radius * c, radius * s, 0.0])
        };
        Pattern::new((0..n).map(place).collect(), way.direction([0.0, 0.0, 1.0]))
    }

    /// What the screws take together is what the load puts on them, whatever it is and however they lie.
    #[test]
    fn nothing_is_lost() {
        let askew = Pose::at(5.0, -3.0, 8.0).turned([1.0, 2.0, 0.5], 40.0);
        let uneven = |way: Pose| {
            let places = [[0.0, 0.0], [30.0, 5.0], [12.0, 40.0], [-8.0, 22.0], [3.0, 9.0]].map(|[x, y]| way.point([x, y, 0.0]));
            Pattern::new(places.to_vec(), way.direction([0.0, 0.0, 1.0]))
        };
        for pattern in [ring(4, 20.0, Pose::default()), ring(3, 9.0, askew), uneven(Pose::facing(0, true)), uneven(askew)] {
            let pulls = [
                Pull { force: [100.0, -40.0, 30.0], at: [50.0, 10.0, 70.0], moment: [0.0; 3] },
                Pull { force: [0.0; 3], at: [0.0; 3], moment: [900.0, 200.0, -4000.0] },
            ];
            let (mut force, mut moment) = ([0.0; 3], [0.0; 3]);
            for (p, (along, across)) in pattern.places.iter().zip(pattern.share(&pulls).unwrap()) {
                let f = add(scale(pattern.way, along), across);
                force = add(force, f);
                moment = add(moment, cross(add(*p, pattern.middle), f));
            }
            let want = pulls.iter().fold([0.0; 3], |m, p| add(m, add(p.moment, cross(p.at, p.force))));
            assert!(length(sub(force, [100.0, -40.0, 30.0])) < 1e-9, "{force:?}");
            assert!(length(sub(moment, want)) < 1e-7, "{moment:?} {want:?}");
        }
    }

    /// Of a plate on a wall with a load beside it: P / n down, and P e r / sum r2 across the line to the middle. Four screws
    /// at the corners of a square of 80 mm, 1 kN at 200 mm from the middle.
    #[test]
    fn a_plate_with_a_load_beside_it() {
        let places = [[-40.0, -40.0, 0.0], [40.0, -40.0, 0.0], [40.0, 40.0, 0.0], [-40.0, 40.0, 0.0]];
        let pattern = Pattern::new(places.to_vec(), [0.0, 0.0, 1.0]);
        let each = pattern.share(&[Pull { force: [0.0, -1000.0, 0.0], at: [200.0, 0.0, 0.0], moment: [0.0; 3] }]).unwrap();
        let turning = 1000.0 * 200.0 / (4.0 * 3200.0);
        let most = each.iter().map(|e| length(e.1)).fold(0.0, f64::max);
        let want = (250.0f64 + turning * 40.0).hypot_(turning * 40.0);
        assert!((most - want).abs() < 1e-9 && each.iter().all(|e| e.0.abs() < 1e-9), "{most} {want}");
        // Standing off the wall it pulls at the upper ones: P z y / sum y2.
        let each = pattern.share(&[Pull { force: [0.0, -1000.0, 0.0], at: [0.0, 0.0, 100.0], moment: [0.0; 3] }]).unwrap();
        for (e, p) in each.iter().zip(&places) {
            assert!((e.0 - 100_000.0 * p[1] / 6400.0).abs() < 1e-9, "{each:?}");
        }
    }

    #[test]
    fn few_screws_let_go() {
        let twist = [Pull { force: [0.0; 3], at: [0.0; 3], moment: [0.0, 0.0, 100.0] }];
        let tip = [Pull { force: [0.0; 3], at: [0.0; 3], moment: [100.0, 0.0, 0.0] }];
        let one = Pattern::new(vec![[0.0; 3]], [0.0, 0.0, 1.0]);
        let row = Pattern::new(vec![[-10.0, 0.0, 0.0], [10.0, 0.0, 0.0]], [0.0, 0.0, 1.0]);
        assert!(one.share(&twist).is_none() && one.share(&tip).is_none() && row.share(&twist).is_some() && row.share(&tip).is_none());
        assert!(one.share(&[Pull { force: [1.0, 2.0, 3.0], at: [0.0; 3], moment: [0.0; 3] }]).is_some());
    }

    /// Stress areas as ISO 898-1 lists them, to three figures.
    #[test]
    fn threads_are_as_large_as_listed() {
        let listed = [2.07, 3.39, 5.03, 8.78, 14.2, 20.1, 36.6, 58.0, 84.3];
        for (t, listed) in nihilo_ir::solid::THREADS.iter().zip(listed) {
            assert!((t.area_mm2() / listed - 1.0).abs() < 0.003, "M{}: {} {listed}", t.wide_mm, t.area_mm2());
        }
    }

    /// Published for M12 of class 8.8 with a factor of 1.25, to three figures: 32.4 kN across and 48.6 kN along.
    #[test]
    fn a_screw_holds_what_the_tables_say() {
        let hole = Form::Cylinder { radius: 6.5, height: 50.0 };
        let spec = SolidSpec { material: "7075".into(), ..SolidSpec::new("Block", "") };
        let spec = spec.cut("hole", hole, &[Pose::default()]);
        let s = Screwed { on: "hole".into(), wide_mm: 12.0, class: "8.8".into(), into: None, deep_mm: 0.0 };
        let of = |force: [f64; 3]| hold(&spec, &s, "pull", &[Pull { force, at: [0.0; 3], moment: [0.0; 3] }]).unwrap();
        let (across, along) = (of([1000.0, 0.0, 0.0]), of([0.0, 0.0, 1000.0]));
        assert!((across.safety / 1.25 / 32.4 - 1.0).abs() < 0.002, "{across:?}");
        assert!((along.safety / 1.25 / 48.6 - 1.0).abs() < 0.002, "{along:?}");
        // Both at once: 1 / 40.5 + 1 / (1.4 x 60.7) of a kilonewton each.
        assert!((of([1000.0, 0.0, 1000.0]).safety - 1.0 / (1.0 / 40.46 + 1.0 / (1.4 * 60.7))).abs() < 0.05);
        // In plastic the thread goes first.
        let soft = Screwed { into: Some("PA12".into()), deep_mm: 10.0, ..s.clone() };
        let held = hold(&spec, &soft, "pull", &[Pull { force: [0.0, 0.0, 1000.0], at: [0.0; 3], moment: [0.0; 3] }]).unwrap();
        // pi d L 7/8 of it is thread, near enough: 0.577 x 48 MPa.
        let want = 0.577 * 48.0 * std::f64::consts::PI * 12.0 * 10.0 * 0.875 / 1000.0;
        assert!(held.weakest == Weakest::Thread && (held.safety / want - 1.0).abs() < 0.01, "{held:?} {want}");
    }
}
