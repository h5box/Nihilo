//! Finds the polygon around a point among many.

use crate::gerber::{Image, Object};
use nihilo_geom::{Grid, Point, Rect, bounds, contains, edges};
use nihilo_ir::Polygon;

/// Height of a row, in millimetres.
const ROW: f64 = 0.2;
const MAX_ROWS: f64 = 10_000.0;

/// Sides of polygons that do not overlap, sorted into rows by height.
#[derive(Default)]
pub struct Locator {
    bottom: f64,
    row: f64,
    rows: Vec<Vec<(Point, Point, usize)>>,
}

impl Locator {
    pub fn new(polygons: &[Polygon]) -> Locator {
        let Some(b) = nihilo_geom::bounds(polygons) else { return Locator::default() };
        let (bottom, height) = (b.min.1, b.max.1 - b.min.1);
        let row = ROW.max(height / MAX_ROWS);
        let mut rows = vec![Vec::new(); (height / row) as usize + 1];
        for (i, p) in polygons.iter().enumerate() {
            for (a, b) in edges(std::slice::from_ref(p)).filter(|(a, b)| a.1 != b.1) {
                let at = |y: f64| ((y - bottom) / row) as usize;
                for r in &mut rows[at(a.1.min(b.1))..=at(a.1.max(b.1))] {
                    r.push((a, b, i));
                }
            }
        }
        Locator { bottom, row, rows }
    }

    /// Index of the polygon the point lies in.
    pub fn find(&self, p: Point) -> Option<usize> {
        let row = (p.1 - self.bottom) / self.row;
        let row = if row >= 0.0 { self.rows.get(row as usize)? } else { return None };
        // A line from the point to the left leaves its polygon an odd number of times.
        let mut odd: Vec<usize> = Vec::new();
        for (a, b, i) in row {
            if (a.1 > p.1) != (b.1 > p.1) && a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) < p.0 {
                match odd.iter().position(|o| o == i) {
                    Some(at) => {
                        odd.swap_remove(at);
                    }
                    None => odd.push(*i),
                }
            }
        }
        odd.first().copied()
    }
}

/// Tells where a layer is dark without joining all that was drawn, which takes much
/// longer.
pub struct Ink<'a> {
    objects: Vec<&'a Object>,
    grid: Grid,
}

impl Ink<'_> {
    pub fn new(image: &Image) -> Ink<'_> {
        let mut ink = Ink { objects: Vec::new(), grid: Grid::new(2.0) };
        for (o, r) in image.objects.iter().filter_map(|o| Some((o, bounds(&o.area)?))) {
            ink.objects.push(o);
            ink.grid.insert(r);
        }
        ink
    }

    pub fn is_at(&self, p: Point) -> bool {
        let near = self.grid.near(&Rect { min: p, max: p });
        // What was drawn last counts.
        near.into_iter().rev().map(|i| self.objects[i]).find(|o| contains(&o.area, p)).is_some_and(|o| o.dark)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_geom::{Shape, subtract};

    #[test]
    fn finds_what_contains() {
        let square = |x: f64, y: f64, size: f64| Shape::rect((x, y), (size, size), 20.0, 0.1 * size).polygon(0.001).into();
        let ring = subtract(&[square(0.0, 0.0, 10.0)], &[square(0.0, 0.0, 6.0)]);
        let polygons = [ring, vec![square(0.0, 0.0, 3.0), square(12.0, 3.0, 4.0)]].concat();
        let locator = Locator::new(&polygons);
        let mut found = [0; 4];
        for i in 0..200 {
            for j in 0..200 {
                let p = (-10.0 + 0.13 * i as f64, -10.0 + 0.11 * j as f64);
                let expected = polygons.iter().position(|q| contains(std::slice::from_ref(q), p));
                assert_eq!(locator.find(p), expected, "{p:?}");
                found[expected.map_or(3, |e| e)] += 1;
            }
        }
        assert!(found.iter().all(|f| *f > 100), "{found:?}");
        assert_eq!(Locator::new(&[]).find((0.0, 0.0)), None);
    }

    #[test]
    fn ink_is_what_was_drawn_last() {
        // A square, a hole in it, a disc in the hole, and a line across all.
        let drawn = "%ADD10R,10X10*%\n%ADD11C,8*%\n%ADD12C,4*%\n%ADD13C,0.6*%\nD10*\nX0Y0D03*\n%LPC*%\nD11*\nX0Y0D03*\n\
                     %LPD*%\nD12*\nX0Y0D03*\n%LPC*%\nD13*\nX-9000000Y1000000D02*\nX9000000Y1000000D01*\n";
        let image = crate::gerber::read(&format!("%FSLAX46Y46*%\n%MOMM*%\n{drawn}M02*\n"));
        let (ink, area) = (Ink::new(&image), image.area());
        let mut dark = 0;
        for i in 0..150 {
            for j in 0..150 {
                let p = (-7.0 + 0.0937 * i as f64, -7.0 + 0.0941 * j as f64);
                assert_eq!(ink.is_at(p), contains(&area, p), "{p:?}");
                dark += u32::from(ink.is_at(p));
            }
        }
        assert!((4000..12000).contains(&dark), "{dark}");
    }
}
