//! What comes how near to what: distances between simple solids, and links that hit each other.

use crate::model::*;
use crate::space::*;
use nihilo_ir::math::Exact as _;
use std::f64::consts::PI;

/// Two solids that touch or stand in each other.
#[derive(Clone, Debug, PartialEq)]
pub struct Clash {
    /// The links, `None` for what stands around.
    pub links: [Option<usize>; 2],
    /// Which of the solids of each.
    pub solids: [usize; 2],
}

impl Shape {
    /// A solid is a core and all that is within a distance of it, so that round things need no search.
    fn round(self) -> f64 {
        match self {
            Shape::Ball { radius } | Shape::Capsule { radius, .. } => radius,
            _ => 0.0,
        }
    }
    /// The point of the core that lies farthest in a direction.
    fn farthest(self, d: V3) -> V3 {
        let side = |x: f64, half: f64| if x < 0.0 { -half } else { half };
        match self {
            Shape::Box { half } => std::array::from_fn(|i| side(d[i], half[i])),
            Shape::Ball { .. } => [0.0; 3],
            Shape::Capsule { half, .. } => [0.0, 0.0, side(d[2], half)],
            Shape::Cylinder { radius, half } => {
                let out = d[0].hypot_(d[1]);
                let [x, y] = if out > 0.0 { [d[0] / out * radius, d[1] / out * radius] } else { [0.0; 2] };
                [x, y, side(d[2], half)]
            }
            Shape::Ellipsoid { half } => {
                let wide: V3 = std::array::from_fn(|i| half[i] * d[i]);
                unit(wide).map_or([0.0; 3], |u| std::array::from_fn(|i| half[i] * u[i]))
            }
        }
    }
    /// Radius of a ball about the origin that holds all of it.
    pub fn size(self) -> f64 {
        match self {
            Shape::Box { half } => norm(half),
            Shape::Ball { radius } => radius,
            Shape::Cylinder { radius, half } => radius.hypot_(half),
            Shape::Capsule { radius, half } => radius + half,
            Shape::Ellipsoid { half } => half.iter().fold(0.0, |m, x| x.max(m)),
        }
    }
}

/// The point nearest to the origin within the hull of up to four points, and which of them carry it.
fn nearest(points: &[V3]) -> (V3, Vec<V3>) {
    let mut best: (f64, V3, Vec<V3>) = (f64::INFINITY, [0.0; 3], Vec::new());
    // Every corner, edge, side and the inside: at most 15 cases, and none of them can be missed.
    for chosen in 1u32..1 << points.len() {
        let some: Vec<V3> = points.iter().enumerate().filter(|(i, _)| chosen >> i & 1 == 1).map(|(_, p)| *p).collect();
        let Some(shares) = foot(&some) else { continue };
        if shares.iter().all(|&s| s >= 0.0) {
            let at = some.iter().zip(&shares).fold([0.0; 3], |sum, (&p, &s)| add(sum, scale(p, s)));
            if dot(at, at) < best.0 {
                best = (dot(at, at), at, some);
            }
        }
    }
    (best.1, best.2)
}

/// Shares of the points in the foot of the perpendicular from the origin onto their plane;
/// `None` if they lie flat.
fn foot(points: &[V3]) -> Option<Vec<f64>> {
    let base = points[0];
    let edges: Vec<V3> = points[1..].iter().map(|&p| sub(p, base)).collect();
    let n = edges.len();
    let mut rows = [[0.0; 4]; 3];
    for i in 0..n {
        for j in 0..n {
            rows[i][j] = dot(edges[i], edges[j]);
        }
        rows[i][n] = -dot(edges[i], base);
    }
    let whole: Vec<f64> = (0..n).map(|i| rows[i][i]).collect();
    // Cholesky would do as well; the matrix is positive, so no rows need to change places.
    for i in 0..n {
        if rows[i][i] <= 1e-14 * whole[i] {
            return None;
        }
        for k in 0..n {
            if k != i {
                let part = rows[k][i] / rows[i][i];
                let row = rows[i];
                rows[k].iter_mut().zip(row).for_each(|(a, b)| *a -= part * b);
            }
        }
    }
    let mut shares = vec![0.0];
    shares.extend((0..n).map(|i| rows[i][n] / rows[i][i]));
    shares[0] = 1.0 - shares.iter().sum::<f64>();
    Some(shares)
}

/// Metres between two solids; 0 when they touch or stand in each other. Gilbert, Johnson and
/// Keerthi, 1988.
pub fn distance(a: &Solid, at: Pose, b: &Solid, bt: Pose) -> f64 {
    let (at, bt) = (at.carry(a.pose), bt.carry(b.pose));
    let round = a.shape.round() + b.shape.round();
    let (a_back, b_back) = (at.turn.back(), bt.turn.back());
    // The farthest point of all differences between a point of one and a point of the other.
    let farthest = |d: V3| {
        let p = at.apply(a.shape.farthest(a_back.apply(d)));
        let q = bt.apply(b.shape.farthest(b_back.apply(scale(d, -1.0))));
        sub(p, q)
    };
    let mut v = sub(at.at, bt.at);
    let size = a.shape.size() + b.shape.size();
    let mut corners: Vec<V3> = Vec::new();
    for _ in 0..200 {
        let long = norm(v);
        if long <= 1e-12 * size {
            return 0.0;
        }
        let w = farthest(scale(v, -1.0));
        // No point is nearer than the plane through w across v.
        let sure = dot(v, w) / long;
        let known = !corners.is_empty();
        if known && (long - sure <= 1e-10 * size || corners.contains(&w)) {
            break;
        }
        corners.push(w);
        let (next, kept) = nearest(&corners);
        if known && norm(next) >= long {
            break;
        }
        (v, corners) = (next, kept);
        if corners.len() == 4 {
            return 0.0; // The origin lies inside.
        }
    }
    (norm(v) - round).max(0.0)
}

/// The pairs of solids of a machine that may meet.
pub struct Touch<'a> {
    bodies: &'a Bodies,
    pairs: Vec<[(Option<usize>, usize); 2]>,
}

impl<'a> Touch<'a> {
    /// Leaves out what cannot move against each other, and neighbours: two links on one joint overlap there in
    /// most descriptions, and their joint has stops.
    pub fn new(bodies: &'a Bodies) -> Touch<'a> {
        let links = &bodies.links;
        // The first link of those that are rigid with this one; `None` with the world.
        let mut rigid: Vec<Option<usize>> = Vec::new();
        for (i, l) in links.iter().enumerate() {
            rigid.push(if l.joint == Joint::Fixed { l.parent.and_then(|p| rigid[p]) } else { Some(i) });
        }
        // Links between two joints of one place have no body of their own.
        let empty = |g: usize| (0..links.len()).all(|i| rigid[i] != Some(g) || (links[i].solids.is_empty() && links[i].mass.kg == 0.0));
        let carrier = |g: Option<usize>| {
            let mut next = g.and_then(|g| links[g].parent);
            while let Some(p) = next {
                match rigid[p] {
                    Some(g) if empty(g) => next = links[g].parent,
                    other => return Some(other),
                }
            }
            None
        };
        let of = |link: Option<usize>, solids: &[Solid]| {
            solids.iter().enumerate().filter(|(_, s)| s.hard).map(|(i, _)| (link, i)).collect::<Vec<_>>()
        };
        let mut all = of(None, &bodies.around);
        all.extend(links.iter().enumerate().flat_map(|(i, l)| of(Some(i), &l.solids)));
        let mut pairs = Vec::new();
        for (n, &a) in all.iter().enumerate() {
            for &b in &all[n + 1..] {
                let (ga, gb) = (a.0.and_then(|i| rigid[i]), b.0.and_then(|i| rigid[i]));
                let neighbours = a.0.is_some() && (carrier(ga) == Some(gb) || carrier(gb) == Some(ga));
                if ga != gb && !neighbours {
                    pairs.push([a, b]);
                }
            }
        }
        Touch { bodies, pairs }
    }

    fn solid(&self, (link, i): (Option<usize>, usize)) -> &Solid {
        &link.map_or(&self.bodies.around, |l| &self.bodies.links[l].solids)[i]
    }

    /// Every pair that touches in these poses, see [`Bodies::poses`].
    pub fn clashes(&self, poses: &[Pose]) -> Vec<Clash> {
        self.within(poses).collect()
    }
    /// Whether nothing touches anything.
    pub fn clear(&self, poses: &[Pose]) -> bool {
        self.within(poses).next().is_none()
    }
    fn within<'b>(&'b self, poses: &'b [Pose]) -> impl Iterator<Item = Clash> + 'b {
        self.pairs.iter().filter_map(move |&[a, b]| {
            let pose = |link: Option<usize>| link.map_or(Pose::NONE, |l| poses[l]);
            let (sa, sb, pa, pb) = (self.solid(a), self.solid(b), pose(a.0), pose(b.0));
            let far = norm(sub(pa.apply(sa.pose.at), pb.apply(sb.pose.at))) > sa.shape.size() + sb.shape.size();
            (!far && distance(sa, pa, sb, pb) <= 0.0).then_some(Clash { links: [a.0, b.0], solids: [a.1, b.1] })
        })
    }

    /// How far one joint can turn from here until its stop or until something touches, down and up, with the first clash
    /// on each side. Looks every degree or millimetre; `None` if something touches already.
    pub fn room(&self, angles: &[f64], joint: usize) -> Option<[(f64, Option<Clash>); 2]> {
        let link = &self.bodies.links[joint];
        let axis = link.joint.axis()?;
        let hinge = matches!(link.joint, Joint::Hinge(_));
        let at = |angle: f64| {
            let mut angles = angles.to_vec();
            angles[joint] = angle;
            self.within(&self.bodies.poses(&angles)).next()
        };
        let start = angles[joint];
        if at(start).is_some() {
            return None;
        }
        let (step, turn) = if hinge { (PI / 180.0, 2.0 * PI) } else { (1e-3, 1.0) };
        let (low, high) = axis.range.unwrap_or((start - turn, start + turn));
        Some([low, high].map(|end| {
            let steps = ((end - start).abs() / step).ceil();
            let mut free = start;
            for i in 1..=steps as usize {
                let next = start + (end - start) * i as f64 / steps;
                if let Some(mut clash) = at(next) {
                    let mut hit = next;
                    for _ in 0..40 {
                        let middle = (free + hit) / 2.0;
                        match at(middle) {
                            Some(c) => (hit, clash) = (middle, c),
                            None => free = middle,
                        }
                    }
                    return (free, Some(clash));
                }
                free = next;
            }
            (free, None)
        }))
    }
}
