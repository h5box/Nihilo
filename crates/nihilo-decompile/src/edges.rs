//! From the line around a board, as it is drawn, to the corners with which a source describes it.

use crate::geometry::{distance, signed_area, to_ring, turned};
use nihilo_geom::{Point, Rect, bounds, edge};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{BoardSpec, Corner, Cutout};

/// How far a point may be from the line or the arc that it is taken for.
const DRAWN_MM: f64 = 0.008;
/// The same for the whole outline and what comes out.
pub const FIT_MM: f64 = 0.02;
/// Two pieces that turn less where they meet go on smoothly.
const SMOOTH_DEG: f64 = 6.0;
/// More points are a picture and no outline.
const MOST_POINTS: usize = 6000;
/// The language takes so many.
const MOST_CORNERS: usize = 200;

/// A line with a direction.
#[derive(Clone, Copy, Debug)]
struct Line {
    at: Point,
    /// Length 1.
    to: Point,
}

#[derive(Clone, Copy, Debug)]
enum Piece {
    Straight(Line),
    Round { from: Point, to: Point, centre: Point, radius: f64, ccw: bool },
}

fn minus(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}

fn cross(a: Point, b: Point) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

/// Degrees from one direction to another, counter-clockwise positive.
fn turn(a: Point, b: Point) -> f64 {
    cross(a, b).atan2_(a.0 * b.0 + a.1 * b.1).to_degrees()
}

impl Line {
    fn through(a: Point, b: Point) -> Line {
        let (d, l) = (minus(b, a), distance(a, b).max(f64::MIN_POSITIVE));
        Line { at: a, to: (d.0 / l, d.1 / l) }
    }

    fn meets(&self, o: &Line) -> Option<Point> {
        let c = cross(self.to, o.to);
        let t = cross(minus(o.at, self.at), o.to) / c;
        (c.abs() > 0.005).then_some((self.at.0 + t * self.to.0, self.at.1 + t * self.to.1))
    }

    fn off(&self, p: Point) -> f64 {
        cross(self.to, minus(p, self.at)).abs()
    }
}

/// The circle through three points.
fn circle(a: Point, b: Point, c: Point) -> Option<(Point, f64)> {
    let (u, v) = (minus(b, a), minus(c, a));
    let d = 2.0 * cross(u, v);
    if d.abs() < 1e-9 {
        return None;
    }
    let (uu, vv) = (u.0 * u.0 + u.1 * u.1, v.0 * v.0 + v.1 * v.1);
    let centre = ((v.1 * uu - u.1 * vv) / d, (u.0 * vv - v.0 * uu) / d);
    Some(((a.0 + centre.0, a.1 + centre.1), centre.0.hypot_(centre.1)))
}

/// An arc through all of these points, with sides short enough to have been one.
fn round(points: &[Point]) -> Option<Piece> {
    let (from, to) = (points[0], points[points.len() - 1]);
    let (centre, radius) = circle(from, points[points.len() / 2], to)?;
    let on = |p: Point| (distance(p, centre) - radius).abs() < DRAWN_MM;
    let middle = |w: &[Point]| ((w[0].0 + w[1].0) / 2.0, (w[0].1 + w[1].1) / 2.0);
    let ccw = cross(minus(points[1], from), minus(points[2], points[1])) > 0.0;
    let bends = |w: &[Point]| (cross(minus(w[1], w[0]), minus(w[2], w[1])) > 0.0) == ccw;
    let whole = points.iter().all(|p| on(*p)) && points.windows(2).all(|w| on(middle(w))) && points.windows(3).all(bends);
    whole.then_some(Piece::Round { from, to, centre, radius, ccw })
}

/// The ring as straight lines and arcs. It begins with the longest side.
fn pieces(ring: &[Point]) -> Vec<Piece> {
    let n = ring.len();
    let longest =
        (0..n).max_by(|a, b| distance(ring[*a], ring[(a + 1) % n]).total_cmp(&distance(ring[*b], ring[(b + 1) % n]))).unwrap_or(0);
    let points: Vec<Point> = (0..=n).map(|i| ring[(longest + i) % n]).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let straight = |j: &usize| {
            let line = Line::through(points[i], points[*j]);
            points[i..=*j].iter().all(|p| line.off(*p) < DRAWN_MM)
        };
        let end = (i + 1..=n).take_while(straight).last().unwrap_or(i + 1);
        let arc = (i + 3..=n).map_while(|j| Some((j, round(&points[i..=j])?))).last();
        match arc.filter(|(j, _)| *j > end) {
            Some((j, piece)) => {
                out.push(piece);
                i = j;
            }
            None => {
                // The longest side knows the direction best.
                let side = (i..end).max_by(|a, b| distance(points[*a], points[a + 1]).total_cmp(&distance(points[*b], points[b + 1])));
                let side = side.unwrap_or(i);
                out.push(Piece::Straight(Line::through(points[side], points[side + 1])));
                i = end;
            }
        }
    }
    out
}

impl Piece {
    fn tangent(&self, p: Point) -> Line {
        match self {
            Piece::Straight(l) => *l,
            Piece::Round { centre, ccw, .. } => {
                let r = Line::through(*centre, p).to;
                Line { at: p, to: if *ccw { (-r.1, r.0) } else { (r.1, -r.0) } }
            }
        }
    }

    /// The tangents where the arc is farthest to the left, right, up or down. There the outline touches the
    /// rectangle around it, and so has to be a corner of the source.
    fn extremes(&self) -> Vec<Line> {
        let Piece::Round { from, to, centre, radius, ccw } = self else { return Vec::new() };
        let sign = if *ccw { 1.0 } else { -1.0 };
        let angle = |p: &Point| (p.1 - centre.1).atan2_(p.0 - centre.0).to_degrees();
        let sweep = (sign * (angle(to) - angle(from))).rem_euclid(360.0);
        let mut out: Vec<(f64, Line)> = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)]
            .map(|(x, y)| (centre.0 + radius * x, centre.1 + radius * y))
            .iter()
            .map(|p| ((sign * (angle(p) - angle(from))).rem_euclid(360.0), self.tangent(*p)))
            .filter(|(at, _)| (0.5..sweep - 0.5).contains(at))
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.into_iter().map(|(_, l)| l).collect()
    }
}

/// Lines around the outline, each with the radius of the corner to the next one and the point where they
/// meet if there is none.
fn lines(pieces: &[Piece]) -> Vec<(Line, f64, Point)> {
    let mut out: Vec<(Line, f64, Point)> = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        let Piece::Round { from, to, radius, .. } = piece else {
            let Piece::Straight(l) = piece else { continue };
            out.push((*l, 0.0, l.at));
            continue;
        };
        let smooth = |other: &Piece, p: Point| {
            let (a, b) = (other.tangent(p), piece.tangent(p));
            turn(a.to, b.to).abs() < SMOOTH_DEG
        };
        let before = &pieces[(i + pieces.len() - 1) % pieces.len()];
        let after = &pieces[(i + 1) % pieces.len()];
        // An arc ends with the tangent that the next one goes on from.
        match out.last_mut().filter(|_| smooth(before, *from)) {
            Some(last) => last.1 = *radius,
            None => out.push((piece.tangent(*from), *radius, *from)),
        }
        out.extend(piece.extremes().into_iter().map(|l| (l, *radius, l.at)));
        if !matches!(after, Piece::Straight(_)) || !smooth(after, *to) {
            out.push((piece.tangent(*to), 0.0, *to));
        }
    }
    out
}

fn micron(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Radius as a person would have chosen it.
fn chosen(r: f64) -> f64 {
    let even = (r * 20.0).round() / 20.0;
    if (even - r).abs() < 0.012 { even } else { micron(r) }
}

/// The outline as corners, counted from the lower left one, and where that is. None if it cannot be said so.
pub fn corners(ring: &[Point]) -> Option<(Point, BoardSpec)> {
    let mut ring = ring.to_vec();
    ring.dedup_by(|a, b| distance(*a, *b) < 1e-4);
    while ring.len() > 3 && distance(ring[0], ring[ring.len() - 1]) < 1e-4 {
        ring.pop();
    }
    if !(3..=MOST_POINTS).contains(&ring.len()) {
        return None;
    }
    if signed_area(&closed(&ring)) < 0.0 {
        ring.reverse();
    }
    let lines = lines(&pieces(&ring));
    let n = lines.len();
    if !(3..=MOST_CORNERS).contains(&n) {
        return None;
    }
    let mut found: Vec<(Point, f64)> = Vec::new();
    for i in 0..n {
        let ((a, radius, _), (b, _, start)) = (&lines[i], &lines[(i + 1) % n]);
        match a.meets(b) {
            Some(p) => found.push((p, chosen(*radius))),
            None if *radius == 0.0 => found.push((*start, 0.0)),
            None => {}
        }
    }
    let r = Rect::around(found.iter().map(|c| c.0))?;
    let mut outline: Vec<Corner> =
        found.iter().map(|(p, r_mm)| Corner { x_mm: micron(p.0 - r.min.0), y_mm: micron(p.1 - r.min.1), r_mm: *r_mm }).collect();
    straightened(&mut outline);
    if outline.len() < 3 {
        return None;
    }
    narrowed(&mut outline);
    let (width_mm, height_mm) = (micron(r.max.0 - r.min.0), micron(r.max.1 - r.min.1));
    let spec = BoardSpec { width_mm, height_mm, corner_mm: 0.0, outline, ..BoardSpec::default() };
    if edge::fault(&spec.outline).is_some() {
        return None;
    }
    let there: Vec<Point> = edge::polygon(&spec).outer.iter().map(|p| (p.0 + r.min.0, p.1 + r.min.1)).collect();
    (alike(&ring, &there)).then_some((r.min, spec))
}

/// Corners on the line between their neighbours are none.
fn straightened(c: &mut Vec<Corner>) {
    let mut i = 0;
    while c.len() > 3 && i < c.len() {
        let n = c.len();
        let [a, p, b] = [i + n - 1, i, i + 1].map(|k| (c[k % n].x_mm, c[k % n].y_mm));
        if distance(a, p) < 0.002 || Line::through(a, b).off(p) < 0.002 && turn(minus(p, a), minus(b, p)).abs() < 90.0 {
            c.remove(i);
        } else {
            i += 1;
        }
    }
}

/// Rounded numbers may leave an arc a thousandth too little room.
fn narrowed(c: &mut [Corner]) {
    for _ in 0..20 {
        let Some(edge::Fault::Radius(i, most)) = edge::fault(c) else { return };
        c[i].r_mm = ((most - 1e-4) * 1000.0).floor().max(0.0) / 1000.0;
    }
}

/// How much of each adjacent side a corner takes per millimetre of radius.
fn takes_per_mm(c: &[Corner], i: usize) -> f64 {
    let n = c.len();
    let [a, p, b] = [i + n - 1, i, i + 1].map(|k| (c[k % n].x_mm, c[k % n].y_mm));
    let (u, v) = (minus(p, a), minus(b, p));
    let (lu, lv) = (u.0.hypot_(u.1), v.0.hypot_(v.1));
    if lu < 1e-9 || lv < 1e-9 {
        return 0.0;
    }
    let (u, v) = ((u.0 / lu, u.1 / lu), (v.0 / lv, v.1 / lv));
    (cross(u, v).atan2_(u.0 * v.0 + u.1 * v.1).abs() / 2.0).tan_()
}

/// An inner corner is as wide as the cutter, whatever was drawn, clamped only where a
/// neighbouring corner leaves less room. Whether any corner changed.
pub fn milled(b: &mut BoardSpec) -> bool {
    let n = b.outline.len();
    if n < 3 || edge::fault(&b.outline).is_some() {
        return false;
    }
    let before = b.outline.clone();
    for (i, corner) in b.outline.iter_mut().enumerate() {
        let [a, p, q] = [i + n - 1, i, i + 1].map(|k| (before[k % n].x_mm, before[k % n].y_mm));
        if cross(minus(p, a), minus(q, p)) < 0.0 {
            corner.r_mm = corner.r_mm.max(Cutout::CUTTER_MM / 2.0);
        }
    }
    let scale: Vec<f64> = (0..n).map(|i| takes_per_mm(&before, i)).collect();
    let fit = |room: f64, s: f64, floor: f64| {
        if s <= 1e-12 { floor } else { (((room / s - 1e-4) * 1000.0).floor() / 1000.0).max(floor) }
    };
    for i in 0..n {
        let k = (i + 1) % n;
        let side = distance((before[i].x_mm, before[i].y_mm), (before[k].x_mm, before[k].y_mm));
        let (ti, tk) = (b.outline[i].r_mm * scale[i], b.outline[k].r_mm * scale[k]);
        if ti + tk <= side {
            continue;
        }
        let (ri, rk) = (b.outline[i].r_mm > before[i].r_mm, b.outline[k].r_mm > before[k].r_mm);
        if ri && !rk {
            b.outline[i].r_mm = fit((side - tk).max(0.0), scale[i], before[i].r_mm);
            if b.outline[i].r_mm * scale[i] + tk > side + 1e-7 {
                b.outline[i].r_mm = before[i].r_mm;
            }
        } else if rk && !ri {
            b.outline[k].r_mm = fit((side - ti).max(0.0), scale[k], before[k].r_mm);
            if ti + b.outline[k].r_mm * scale[k] > side + 1e-7 {
                b.outline[k].r_mm = before[k].r_mm;
            }
        } else if ri && rk {
            let (bi, bk) = (before[i].r_mm * scale[i], before[k].r_mm * scale[k]);
            let avail = (side - bi - bk).max(0.0);
            let added = (ti - bi) + (tk - bk);
            if added > 1e-12 {
                let ratio = (avail / added).clamp(0.0, 1.0);
                b.outline[i].r_mm = fit(bi + (ti - bi) * ratio, scale[i], before[i].r_mm);
                b.outline[k].r_mm = fit(bk + (tk - bk) * ratio, scale[k], before[k].r_mm);
            }
            if b.outline[i].r_mm * scale[i] + b.outline[k].r_mm * scale[k] > side + 1e-7 {
                b.outline[i].r_mm = before[i].r_mm;
                b.outline[k].r_mm = before[k].r_mm;
            }
        }
    }
    for _ in 0..=n {
        match edge::fault(&b.outline) {
            None => break,
            Some(edge::Fault::Radius(idx, _)) => {
                let mut reverted = false;
                for j in [idx, (idx + n - 1) % n, (idx + 1) % n] {
                    if b.outline[j].r_mm > before[j].r_mm {
                        b.outline[j].r_mm = before[j].r_mm;
                        reverted = true;
                    }
                }
                if !reverted {
                    b.outline.clone_from(&before);
                    break;
                }
            }
            Some(_) => {
                b.outline.clone_from(&before);
                break;
            }
        }
    }
    b.outline != before
}

/// Whether two lines run along each other. Bulges and notches both count.
pub fn alike(a: &[Point], b: &[Point]) -> bool {
    let near = |line: &[Point], other: &[Point]| line.iter().all(|p| to_ring(*p, other) <= FIT_MM);
    near(a, b) && near(b, a)
}

fn closed(ring: &[Point]) -> Vec<Point> {
    ring.iter().chain(ring.first()).copied().collect()
}

/// A rectangle with round corners, turned, that a ring is; so also a slot. Its middle is that of the files.
pub fn cutout(ring: &[Point], rounded: impl Fn(&[Point], Rect) -> Option<f64>) -> Option<Cutout> {
    let longest = |l: &Line| ring.iter().map(|p| minus(*p, l.at)).map(|d| (d.0 * l.to.0 + d.1 * l.to.1).abs()).fold(0.0, f64::max);
    let straight = pieces(ring).into_iter().filter_map(|p| if let Piece::Straight(l) = p { Some(l) } else { None });
    let side = straight.max_by(|a, b| longest(a).total_cmp(&longest(b)));
    let angle = side.map_or(0.0, |l| turn((1.0, 0.0), l.to).rem_euclid(180.0));
    let rot_deg = if [0.0, 90.0, 180.0].iter().any(|a| (a - angle).abs() < 0.05) { 0.0 } else { micron(angle) };
    let upright: Vec<Point> = ring.iter().map(|p| turned(*p, -rot_deg)).collect();
    let r = bounds(&[upright.clone().into()])?;
    let corner_mm = rounded(&upright, r)?;
    let (x_mm, y_mm) = turned(((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0), rot_deg);
    let (w_mm, h_mm) = (micron(r.max.0 - r.min.0), micron(r.max.1 - r.min.1));
    Some(Cutout { x_mm, y_mm, w_mm, h_mm, corner_mm: corner_mm.min(w_mm.min(h_mm) / 2.0), rot_deg })
}
