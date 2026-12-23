//! Places for a text beside something.

use nihilo_geom::Point;

/// A place for the middle of a text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: Point,
    /// It reads upwards.
    pub upright: bool,
    /// How much worse than the best one, in millimetres of distance.
    pub cost: f64,
}

/// A rectangle: lower left and upper right corner.
pub type Area = (Point, Point);

/// Letters that read upwards are a little harder to read.
const UPRIGHT: f64 = 0.5;
/// Off the middle of a side, but flush with one of its ends.
const FLUSH: f64 = 0.3;
/// Below, and to the side: when all else is equal, designators stand above.
const BELOW: f64 = 0.1;
const SIDE: f64 = 0.2;

/// The size a text of `size` has when it is turned like that.
pub fn turned(size: (f64, f64), upright: bool) -> (f64, f64) {
    if upright { (size.1, size.0) } else { size }
}

/// Around an area, `gap` away from it: at the middle of a side or flush with one
/// of its ends.
pub fn around(area: Area, size: (f64, f64), gap: f64) -> Vec<Spot> {
    let ((x0, y0), (x1, y1)) = area;
    let mut out = Vec::new();
    for upright in [false, true] {
        let (w, h) = turned(size, upright);
        let turn = if upright { UPRIGHT } else { 0.0 };
        let mut add = |at: Point, cost: f64| out.push(Spot { at, upright, cost: cost + turn });
        let flush = |a: f64, b: f64, l: f64| [((a + b) / 2.0, 0.0), (a + l / 2.0, FLUSH), (b - l / 2.0, FLUSH)];
        for (x, cost) in flush(x0, x1, w) {
            add((x, y1 + gap + h / 2.0), cost);
            add((x, y0 - gap - h / 2.0), cost + BELOW);
        }
        for (y, cost) in flush(y0, y1, h) {
            add((x0 - gap - w / 2.0, y), cost + SIDE);
            add((x1 + gap + w / 2.0, y), cost + SIDE);
        }
    }
    out
}

/// Like [`around`], at several distances and at every place along the sides from
/// where the text still faces the area.
pub fn along(area: Area, size: (f64, f64), gap: f64) -> Vec<Spot> {
    const FARTHER: [f64; 6] = [0.0, 0.15, 0.35, 0.65, 1.05, 1.55];
    const STEP: f64 = 0.25;
    let ((x0, y0), (x1, y1)) = area;
    let mut out = Vec::new();
    for upright in [false, true] {
        let (w, h) = turned(size, upright);
        // Beside something tall and narrow it looks as good.
        let turn = if upright && y1 - y0 < 1.5 * (x1 - x0) { UPRIGHT } else { 0.0 };
        let slide = |a: f64, b: f64, l: f64| {
            let middle = (a + b) / 2.0;
            let far = ((b - a) / 2.0 + l / 2.0) / STEP;
            // How far from the middle, or from flush with an end.
            let off = move |v: f64| {
                let ends = [a + l / 2.0, b - l / 2.0].map(|e| (v - e).abs() + FLUSH);
                (v - middle).abs().min(ends[0]).min(ends[1]).min(1.0)
            };
            let steps = (-(far as i32)..=far as i32).map(move |k| middle + f64::from(k) * STEP);
            steps.chain([a + l / 2.0, b - l / 2.0]).map(move |v| (v, 0.5 * off(v))).collect::<Vec<_>>()
        };
        for more in FARTHER {
            let away = gap + more;
            let mut add = |at: Point, cost: f64| out.push(Spot { at, upright, cost: cost + turn + more });
            for (x, cost) in slide(x0, x1, w) {
                add((x, y1 + away + h / 2.0), cost);
                add((x, y0 - away - h / 2.0), cost + BELOW);
            }
            for (y, cost) in slide(y0, y1, h) {
                add((x0 - away - w / 2.0, y), cost + SIDE);
                add((x1 + away + w / 2.0, y), cost + SIDE);
            }
        }
    }
    out
}

/// On the four sides of a point, just outside of the area around it.
pub fn beside(point: Point, area: Area, size: (f64, f64), gap: f64) -> Vec<Spot> {
    let ((x0, y0), (x1, y1)) = area;
    let mut out = Vec::new();
    for upright in [false, true] {
        let (w, h) = turned(size, upright);
        let turn = if upright { UPRIGHT } else { 0.0 };
        let mut add = |at: Point, away: f64| out.push(Spot { at, upright, cost: away + turn });
        add((x0 - gap - w / 2.0, point.1), point.0 - x0);
        add((x1 + gap + w / 2.0, point.1), x1 - point.0);
        add((point.0, y1 + gap + h / 2.0), y1 - point.1);
        add((point.0, y0 - gap - h / 2.0), point.1 - y0);
    }
    out
}

/// Everywhere around a point, the closer the better, best straight beside it.
/// The names of the pins of a socket should all read the same way.
pub fn field(point: Point, size: (f64, f64), reach: f64) -> Vec<Spot> {
    const STEP: f64 = 0.25;
    const UPRIGHT: f64 = 2.0;
    let n = (reach / STEP) as i32;
    let mut out = Vec::new();
    for upright in [false, true] {
        let (w, h) = turned(size, upright);
        let turn = if upright { UPRIGHT } else { 0.0 };
        for (i, j) in (-n..=n).flat_map(|i| (-n..=n).map(move |j| (i, j))) {
            let (x, y) = (f64::from(i) * STEP, f64::from(j) * STEP);
            // From the point to the text, not to its middle.
            let (dx, dy) = ((x.abs() - w / 2.0).max(0.0), (y.abs() - h / 2.0).max(0.0));
            let away = (dx * dx + dy * dy).sqrt();
            let off = x.abs().min(y.abs());
            out.push(Spot { at: (point.0 + x, point.1 + y), upright, cost: away + 0.5 * off + turn });
        }
    }
    out
}
