//! Whether a solid can be cut from one sheet and bent, and the sheet it is cut from.

use crate::rays::{add, dot, scale, sub};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::{Form, Loop, Outline, Pose, SolidSpec, Work};
use nihilo_ir::{Diag, Diags, Severity};

/// JLCCNC, "Sheet Metal Design Guidelines" of 2026-04-22, in thicknesses of the sheet.
const RADIUS: f64 = 1.0;
const HOLE: f64 = 1.0;
const HOLE_TO_EDGE: f64 = 1.5;
const HOLE_TO_BEND: f64 = 2.0;
const FLANGE: f64 = 3.0;
const THICK_MM: [f64; 2] = [0.5, 6.0];
/// Its least radius for a metal that cracks more easily, and the middle of the range that it gives for
/// where the neutral layer lies.
const METALS: [(&str, f64, f64); 5] =
    [("5052", RADIUS, 0.415), ("304", RADIUS, 0.45), ("DC01", RADIUS, 0.35), ("6061", 3.0, 0.415), ("", RADIUS, 0.415)];
const ROUNDING_MM: f64 = 1e-6;

/// The flat sheet around everything that is cut from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blank {
    pub size_mm: [f64; 2],
    pub thick_mm: f64,
    pub bends: usize,
}

/// A flat part of the sheet: where it stands, seen as in `Flange::place`, and where it lay.
struct Leaf<'a> {
    name: &'a str,
    /// The leaf it was bent from.
    from: Option<usize>,
    place: Pose,
    flat: Pose,
    /// Corners of what surrounds it, in its own x and y.
    low: [f64; 2],
    high: [f64; 2],
    outline: Outline,
    /// How much of the sheet before `low` in y is the bend.
    allowance: f64,
    /// Bends at its edges: from, to, and how far the outer face reaches beyond.
    bends: Vec<([f64; 2], [f64; 2], f64)>,
}

struct Sheet<'a> {
    leaves: Vec<Leaf<'a>>,
    thick: f64,
}

fn metal(material: &str) -> Option<(&'static str, f64, f64)> {
    METALS.into_iter().find(|m| m.0 == material)
}

/// The sheet that a solid is made of, `None` when its first form is none.
fn unfold(spec: &SolidSpec) -> Option<Sheet<'_>> {
    let first = spec.features.first()?;
    let Work::Add { form, places } = &first.work else { return None };
    let [place] = places[..] else { return None };
    let (outline, low_z, thick) = match form {
        Form::Box { low, high } => (Loop::rect([low[0], low[1]], [high[0], high[1]]).into(), low[2], high[2] - low[2]),
        Form::Prism { outline, height } => (outline.clone(), 0.0, *height),
        Form::Cylinder { radius, height } => (Loop::circle([0.0; 2], *radius).into(), 0.0, *height),
        Form::Turned { .. } => return None,
    };
    let (low, high) = around(&points(&outline.outer));
    if thick >= (high[0] - low[0]).min(high[1] - low[1]) {
        return None;
    }
    let place = Pose::at(0.0, 0.0, low_z).then(&place);
    let flat = Pose::default();
    let mut leaves = vec![Leaf { name: &first.name, from: None, place, flat, low, high, outline, allowance: 0.0, bends: Vec::new() }];
    let neutral = metal(&spec.material).map_or(0.5, |m| m.2);
    for f in &spec.flanges {
        let (edge, from) = (spec.edge_of(f)?, leaves.iter().position(|l| l.name == f.on)?);
        let place = f.place(&edge);
        // The edge as the leaf itself sees it, whatever way it was turned.
        let inside = |p: [f64; 3]| back(&leaves[from].place, p);
        let ends = [-1.0, 1.0].map(|s| inside(edge.at.point([f.beside_mm + s * f.wide_mm / 2.0, 0.0, 0.0])));
        let ends = ends.map(|p| [p[0], p[1]]);
        let turn = [("back", 0.0), ("left", 90.0), ("front", 180.0), ("right", -90.0)].into_iter().find(|e| e.0 == f.side)?.1;
        let allowance = f.allowance_mm(neutral);
        let middle = [(ends[0][0] + ends[1][0]) / 2.0, (ends[0][1] + ends[1][1]) / 2.0];
        let edge = Pose::at(middle[0], middle[1], 0.0).turned([0.0, 0.0, 1.0], turn);
        let flat = Pose::at(0.0, allowance, 0.0).then(&edge).then(&leaves[from].flat);
        let round = f.radius_mm + f.thick_mm;
        leaves[from].bends.push((ends[0], ends[1], round));
        let half = f.wide_mm / 2.0;
        let (low, high) = ([-half, 0.0], [half, f.straight_mm()]);
        let bends = vec![([-half, 0.0], [half, 0.0], round)];
        leaves.push(Leaf {
            name: &f.name,
            from: Some(from),
            place,
            flat,
            low,
            high,
            outline: Loop::rect(low, high).into(),
            allowance,
            bends,
        });
    }
    Some(Sheet { leaves, thick })
}

/// How large a sheet it takes and how often that is bent. The lengths are those that the
/// usual tables give; the maker corrects them for the machine.
pub fn blank(spec: &SolidSpec) -> Option<Blank> {
    let sheet = unfold(spec)?;
    let corners: Vec<[f64; 2]> = sheet.leaves.iter().flat_map(Leaf::lay).collect();
    let (low, high) = around(&corners);
    Some(Blank { size_mm: [high[0] - low[0], high[1] - low[1]], thick_mm: sheet.thick, bends: spec.flanges.len() })
}

impl Leaf<'_> {
    /// Corners of the leaf and its bend in the flat sheet.
    fn lay(&self) -> Vec<[f64; 2]> {
        let own = if self.from.is_some() {
            let y = self.low[1] - self.allowance;
            vec![[self.low[0], y], [self.high[0], y], self.high, [self.low[0], self.high[1]]]
        } else {
            points(&self.outline.outer)
        };
        own.into_iter().map(|p| self.flat.point([p[0], p[1], 0.0])).map(|p| [p[0], p[1]]).collect()
    }
}

/// A place outside as something that stands there sees it.
fn back(place: &Pose, p: [f64; 3]) -> [f64; 3] {
    let d = sub(p, place.at_mm);
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|axis| dot(place.direction(axis), d))
}

/// Points along a line, close enough together that none between them matters.
fn points(l: &Loop) -> Vec<[f64; 2]> {
    const STEPS: u32 = 64;
    match l {
        Loop::Circle { centre, radius } => (0..STEPS)
            .map(|i| {
                let (s, c) = (std::f64::consts::TAU * f64::from(i) / f64::from(STEPS)).sin_cos_();
                [centre[0] + radius * c, centre[1] + radius * s]
            })
            .collect(),
        Loop::Path { start, pieces } => {
            let (mut out, mut from) = (Vec::new(), *start);
            for p in pieces {
                if let Some(via) = p.via {
                    out.extend(arc(from, via, p.to, STEPS / 4));
                }
                out.push(p.to);
                from = p.to;
            }
            out
        }
    }
}

/// Points on the arc through three, without the ends.
fn arc(a: [f64; 2], via: [f64; 2], b: [f64; 2], steps: u32) -> Vec<[f64; 2]> {
    let (p, q) = ([via[0] - a[0], via[1] - a[1]], [b[0] - a[0], b[1] - a[1]]);
    let twice = 2.0 * (p[0] * q[1] - p[1] * q[0]);
    if twice.abs() < 1e-12 {
        return vec![via];
    }
    let (pp, qq) = (p[0] * p[0] + p[1] * p[1], q[0] * q[0] + q[1] * q[1]);
    let c = [a[0] + (q[1] * pp - p[1] * qq) / twice, a[1] + (p[0] * qq - q[0] * pp) / twice];
    let radius = (a[0] - c[0]).hypot_(a[1] - c[1]);
    let angle = |p: [f64; 2]| (p[1] - c[1]).atan2_(p[0] - c[0]);
    let start = angle(a);
    let left = (angle(b) - start).rem_euclid(std::f64::consts::TAU);
    // Which way round leads past the point in the middle.
    let sweep = if (angle(via) - start).rem_euclid(std::f64::consts::TAU) < left { left } else { left - std::f64::consts::TAU };
    (1..steps)
        .map(|i| {
            let (s, k) = (start + sweep * f64::from(i) / f64::from(steps)).sin_cos_();
            [c[0] + radius * k, c[1] + radius * s]
        })
        .collect()
}

fn around(points: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    points.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(low, high), p| {
        ([low[0].min(p[0]), low[1].min(p[1])], [high[0].max(p[0]), high[1].max(p[1])])
    })
}

/// Distance of a point from a straight piece.
fn away(p: [f64; 2], (a, b): ([f64; 2], [f64; 2])) -> f64 {
    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0.0 { ((q[0] * d[0] + q[1] * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
    (q[0] - t * d[0]).hypot_(q[1] - t * d[1])
}

fn inside(p: [f64; 2], line: &[[f64; 2]]) -> bool {
    let sides = line.iter().zip(line.iter().cycle().skip(1));
    sides.filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]).count() % 2 == 1
}

/// By how much two boxes reach into each other in the direction in which they do so least, not above
/// zero when a plane fits between them. A box is its middle and three half edges.
fn shared(a: &([f64; 3], [[f64; 3]; 3]), b: &([f64; 3], [[f64; 3]; 3])) -> f64 {
    let mut ways: Vec<[f64; 3]> = a.1.iter().chain(&b.1).copied().collect();
    ways.extend(a.1.iter().flat_map(|u| b.1.iter().map(|v| crate::rays::cross(*u, *v))));
    let apart = sub(b.0, a.0);
    let mut least = f64::INFINITY;
    for way in ways {
        let l = crate::rays::length(way);
        // Edges that run the same way span nothing.
        if l < 1e-9 {
            continue;
        }
        let way = scale(way, 1.0 / l);
        let reach: f64 = a.1.iter().chain(&b.1).map(|h| dot(*h, way).abs()).sum();
        least = least.min(reach - dot(apart, way).abs());
    }
    least
}

/// What a maker of sheet metal would send back, as `M006`.
pub(crate) fn judge(spec: &SolidSpec) -> Diags {
    let mut diags = Diags::default();
    let mut tell = |severity: Severity, feature: Option<&str>, what: String, help: String| {
        let subject = feature.map_or(spec.name.clone(), |f| format!("{}/{f}", spec.name));
        let mut d = Diag::warning("M006", format!("{subject} {what}")).about(subject).help(help);
        d.severity = severity;
        d.span = feature.and_then(|f| spec.features.iter().find(|x| x.name == f)).and_then(|f| f.span.clone());
        diags.push(d);
    };
    let (error, warning) = (Severity::Error, Severity::Warning);
    let Some(sheet) = unfold(spec) else {
        let first = spec.features.first().map(|f| f.name.as_str());
        let help = match spec.drawn() {
            Some(_) => {
                "a sheet is unfolded from its flanges, which a file does not name: write them here, or say `made milled` or `made printed`"
            }
            None => "begin with a flat `box` or `plate` whose height is the thickness of the sheet",
        };
        tell(error, first, "is no sheet".into(), help.into());
        return diags;
    };
    let t = sheet.thick;
    if !(THICK_MM[0]..=THICK_MM[1]).contains(&t) {
        let help = format!("sheets of {} to {} mm are usual", THICK_MM[0], THICK_MM[1]);
        tell(warning, Some(sheet.leaves[0].name), format!("is {t} mm thick"), help);
    }
    let known = metal(&spec.material);
    if known.is_none() {
        let help = "write `material \"5052\"`, or \"304\" or \"DC01\"";
        tell(warning, None, format!("is to be cut from a sheet and bent, and {} is not sold for that", spec.material), help.into());
    }
    let least = known.map_or(RADIUS, |m| m.1) * t;
    for f in &spec.flanges {
        if f.radius_mm < least - ROUNDING_MM {
            let what = format!("is bent around a radius of {} mm, at which the sheet may crack", f.radius_mm);
            tell(warning, Some(&f.name), what, format!("write `radius {least}mm` or more"));
        }
        if f.length_mm < FLANGE * t - ROUNDING_MM {
            let what = format!("is {} mm long, too short for the tool that bends it", f.length_mm);
            tell(warning, Some(&f.name), what, format!("make it {} mm or longer", FLANGE * t));
        }
    }
    others(spec, &sheet, &mut tell);
    for f in &spec.features {
        if let Work::Cut { form, places } = &f.work
            && !f.name.ends_with(".relief")
        {
            places.iter().for_each(|p| cut(&f.name, form, p, &sheet, &mut tell));
        }
    }
    clashes(&sheet, t, &mut tell);
    diags
}

type Tell<'a> = dyn FnMut(Severity, Option<&str>, String, String) + 'a;

/// Forms that belong to no sheet, and edges that a laser does not make.
fn others(spec: &SolidSpec, sheet: &Sheet, tell: &mut Tell) {
    for f in &spec.features {
        match &f.work {
            Work::Add { .. } => {
                let bent = f.name.strip_suffix(".bend").unwrap_or(&f.name);
                if !sheet.leaves.iter().any(|l| l.name == bent) {
                    let help = "bend it out of the sheet with `flange`, or make it a solid of its own that is screwed on";
                    tell(Severity::Error, Some(&f.name), "is no part of the sheet".into(), help.into());
                }
            }
            Work::Round { edges, .. } | Work::Bevel { edges, .. } => {
                let flat = |s: &str| s.ends_with(".top") || s.ends_with(".bottom");
                if edges.iter().any(|e| flat(&e.0) || flat(&e.1)) {
                    let help = "leave it out, or have the solid milled; corners seen from above can be round";
                    tell(Severity::Warning, Some(&f.name), "shapes the edge of the sheet, which a laser cuts straight".into(), help.into());
                }
            }
            // What comes from a file is no sheet, which was said before.
            Work::Cut { .. } | Work::File(_) => {}
        }
    }
}

/// One place of something that is cut out.
fn cut(name: &str, form: &Form, place: &Pose, sheet: &Sheet, tell: &mut Tell) {
    let t = sheet.thick;
    // Its line, from where to where along its own z, and the width of a round one.
    let (line, low, high, across) = match form {
        Form::Cylinder { radius, height } => (points(&Loop::circle([0.0; 2], *radius)), 0.0, *height, Some(2.0 * radius)),
        Form::Box { low, high } => (points(&Loop::rect([low[0], low[1]], [high[0], high[1]])), low[2], high[2], None),
        Form::Prism { outline, height } => {
            let across = if let Loop::Circle { radius, .. } = outline.outer { Some(2.0 * radius) } else { None };
            (points(&outline.outer), 0.0, *height, across)
        }
        Form::Turned { outline } => {
            let line = points(&outline.outer);
            let (low, high) = around(&line);
            // The bottom of a sunk head is a step; a cone has none.
            let step = line.iter().zip(line.iter().cycle().skip(1)).any(|(a, b)| {
                (a[1] - b[1]).abs() < ROUNDING_MM
                    && (a[0] - b[0]).abs() > ROUNDING_MM
                    && a[1] > low[1] + ROUNDING_MM
                    && a[1] < high[1] - ROUNDING_MM
            });
            if step {
                let help = "let the head stand on the sheet, or sink it with `cone`";
                tell(Severity::Warning, Some(name), "has a step, and a laser cuts straight through".into(), help.into());
            }
            (points(&Loop::circle([0.0; 2], high[0])), low[1], high[1], None)
        }
    };
    if let Some(across) = across.filter(|a| *a < HOLE * t - ROUNDING_MM) {
        let help = format!("make it {} mm wide, as wide as the sheet is thick, or have it drilled", HOLE * t);
        tell(Severity::Warning, Some(name), format!("is a hole of {across} mm in a sheet of {t} mm"), help);
    }
    let axis = place.direction([0.0, 0.0, 1.0]);
    for leaf in &sheet.leaves {
        let at = |p: &[f64; 2], z: f64| back(&leaf.place, place.point([p[0], p[1], z]));
        let edge = points(&leaf.outline.outer);
        let along = dot(axis, leaf.place.direction([0.0, 0.0, 1.0])).abs();
        if along < 0.9999 {
            // Something that lies askew takes from the leaf where a point of it is inside.
            let steps = ((high - low) / t * 2.0).ceil().clamp(2.0, 400.0) as u32;
            let within = |p: [f64; 3]| p[2] > 1e-3 && p[2] < t - 1e-3 && inside([p[0], p[1]], &edge);
            let hits = line.iter().any(|p| (0..=steps).any(|i| within(at(p, low + (high - low) * f64::from(i) / f64::from(steps)))));
            if hits {
                let help = "a laser cuts at right angles to the sheet: turn it so";
                tell(Severity::Warning, Some(name), format!("goes into {} along the sheet or askew", leaf.name), help.into());
            }
            continue;
        }
        let ends = [at(&[0.0; 2], low)[2], at(&[0.0; 2], high)[2]];
        let (from, to) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
        if to < ROUNDING_MM || from > t - ROUNDING_MM {
            continue;
        }
        let seen: Vec<[f64; 2]> = line.iter().map(|p| at(p, 0.0)).map(|p| [p[0], p[1]]).collect();
        // Beside the leaf, but over a bend of it.
        let bent = |p: [f64; 2]| {
            leaf.bends.iter().any(|(a, b, round)| {
                let l = (b[0] - a[0]).hypot_(b[1] - a[1]);
                let along = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / l;
                along > 0.0 && along < l && away(p, (*a, *b)) < *round
            })
        };
        let bent = seen.iter().any(|p| !inside(*p, &edge) && bent(*p));
        let touches = bent || seen.iter().any(|p| inside(*p, &edge));
        if !touches {
            continue;
        }
        if from > ROUNDING_MM || to < t - ROUNDING_MM {
            let help = "write `through`: a laser leaves no floor";
            tell(Severity::Warning, Some(name), format!("ends inside of {}", leaf.name), help.into());
        }
        let near = |far: &dyn Fn([f64; 2]) -> f64| seen.iter().map(|p| far(*p)).fold(f64::INFINITY, f64::min);
        let bend = if bent { 0.0 } else { near(&|p| leaf.bends.iter().map(|b| away(p, (b.0, b.1))).fold(f64::INFINITY, f64::min)) };
        if bend < HOLE_TO_BEND * t - ROUNDING_MM {
            let help = format!("keep {} mm away from where the sheet begins to bend, or it is pulled out of shape", HOLE_TO_BEND * t);
            tell(Severity::Warning, Some(name), format!("is {bend:.2} mm from a bend of {}", leaf.name), help);
        }
        // What cuts through an edge is no hole.
        if seen.iter().all(|p| inside(*p, &edge)) {
            let sides: Vec<_> = edge.iter().copied().zip(edge.iter().copied().cycle().skip(1)).collect();
            let rim = near(&|p| sides.iter().map(|s| away(p, *s)).fold(f64::INFINITY, f64::min));
            if rim < HOLE_TO_EDGE * t - ROUNDING_MM && rim < bend - ROUNDING_MM {
                let help = format!("leave {} mm beside it", HOLE_TO_EDGE * t);
                tell(Severity::Warning, Some(name), format!("is {rim:.2} mm from the edge of {}", leaf.name), help);
            }
        }
    }
}

/// Parts of the sheet that need the same place, flat or bent.
fn clashes(sheet: &Sheet, t: f64, tell: &mut Tell) {
    let standing = |l: &Leaf| {
        let (x, y) = ((l.low[0] + l.high[0]) / 2.0, (l.low[1] + l.high[1]) / 2.0);
        let half = [[(l.high[0] - l.low[0]) / 2.0, 0.0, 0.0], [0.0, (l.high[1] - l.low[1]) / 2.0, 0.0], [0.0, 0.0, t / 2.0]];
        (l.place.point([x, y, t / 2.0]), half.map(|h| l.place.direction(h)))
    };
    let lying = |l: &Leaf| {
        let low = l.low[1] - l.allowance;
        let middle = [(l.low[0] + l.high[0]) / 2.0, (low + l.high[1]) / 2.0, 0.0];
        let half = [[(l.high[0] - l.low[0]) / 2.0, 0.0, 0.0], [0.0, (l.high[1] - low) / 2.0, 0.0], [0.0, 0.0, 1.0]];
        (add(l.flat.point(middle), [0.0; 3]), half.map(|h| l.flat.direction(h)))
    };
    for (j, b) in sheet.leaves.iter().enumerate() {
        for (i, a) in sheet.leaves[..j].iter().enumerate() {
            if shared(&lying(a), &lying(b)) > 1e-3 {
                let help = "make one of them shorter or narrower: before it is bent the sheet is flat";
                tell(Severity::Error, Some(b.name), format!("and {} need the same piece of the sheet", a.name), help.into());
            } else if b.from != Some(i) && shared(&standing(a), &standing(b)) > 1e-3 {
                let help = "make one of them shorter, or bend it the other way";
                tell(Severity::Error, Some(b.name), format!("is bent into {}", a.name), help.into());
            }
        }
    }
}
