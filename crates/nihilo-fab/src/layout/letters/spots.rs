//! Places for a text beside something.

use nihilo_geom::Point;

/// A place for the middle of a text, seen from the origin of what it belongs to.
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

/// All around an area, `gap` away from it: at the middle of a side or flush
/// with one of its ends.
pub fn around(area: Area, size: (f64, f64), gap: f64) -> Vec<Spot> {
    let ((x0, y0), (x1, y1)) = area;
    let mut out = Vec::new();
    for upright in [false, true] {
        let (w, h) = if upright { (size.1, size.0) } else { size };
        // Text looks best along the longer side.
        let turned = if upright { UPRIGHT } else { 0.0 };
        let mut add = |at: Point, cost: f64| out.push(Spot { at, upright, cost: cost + turned });
        let flush = |a: f64, b: f64, l: f64| [((a + b) / 2.0, 0.0), (a + l / 2.0, 0.3), (b - l / 2.0, 0.3)];
        for (x, cost) in flush(x0, x1, w) {
            add((x, y1 + gap + h / 2.0), cost);
            add((x, y0 - gap - h / 2.0), cost + 0.1);
        }
        for (y, cost) in flush(y0, y1, h) {
            add((x0 - gap - w / 2.0, y), cost + 0.2);
            add((x1 + gap + w / 2.0, y), cost + 0.2);
        }
    }
    out
}

/// On the four sides of a point, just outside of the area around it.
pub fn beside(point: Point, area: Area, size: (f64, f64), gap: f64) -> Vec<Spot> {
    let ((x0, y0), (x1, y1)) = area;
    let mut out = Vec::new();
    for upright in [false, true] {
        let (w, h) = if upright { (size.1, size.0) } else { size };
        let turned = if upright { UPRIGHT } else { 0.0 };
        let mut add = |at: Point, away: f64| out.push(Spot { at, upright, cost: away + turned });
        add((x0 - gap - w / 2.0, point.1), point.0 - x0);
        add((x1 + gap + w / 2.0, point.1), x1 - point.0);
        add((point.0, y1 + gap + h / 2.0), y1 - point.1);
        add((point.0, y0 - gap - h / 2.0), point.1 - y0);
    }
    out
}
