use crate::boundary::Boundary;
use nihilo_geom::exact::{self, Area};

/// A body whose cross-section changes only at certain heights.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Solid {
    pub name: String,
    /// `#rrggbb`
    pub color: String,
    /// From bottom to top, without gaps.
    layers: Vec<Layer>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layer {
    pub from: f64,
    pub to: f64,
    pub area: Vec<Area>,
}

/// Heights closer than this are the same.
const SAME_MM: f64 = 1e-6;

impl Solid {
    pub fn new(name: &str, color: &str) -> Solid {
        Solid { name: name.into(), color: color.into(), layers: Vec::new() }
    }

    /// Fills `area` between two heights.
    pub fn add(&mut self, from: f64, to: f64, area: &[Area]) {
        self.change(from, to, |old| exact::union(old, area));
    }

    /// Empties `area` between two heights.
    pub fn cut(&mut self, from: f64, to: f64, area: &[Area]) {
        self.change(from, to, |old| exact::subtract(old, area));
    }

    fn change(&mut self, from: f64, to: f64, f: impl Fn(&[Area]) -> Vec<Area>) {
        if to - from < SAME_MM {
            return;
        }
        match (self.layers.first(), self.layers.last()) {
            (Some(first), Some(last)) => {
                let (low, high) = (first.from, last.to);
                if from < low - SAME_MM {
                    self.layers.insert(0, Layer { from, to: low, area: Vec::new() });
                }
                if to > high + SAME_MM {
                    self.layers.push(Layer { from: high, to, area: Vec::new() });
                }
            }
            _ => self.layers.push(Layer { from, to, area: Vec::new() }),
        }
        for z in [from, to] {
            if let Some(i) = self.layers.iter().position(|l| z > l.from + SAME_MM && z < l.to - SAME_MM) {
                let mut upper = self.layers[i].clone();
                self.layers[i].to = z;
                upper.from = z;
                self.layers.insert(i + 1, upper);
            }
        }
        for l in &mut self.layers {
            let middle = (l.from + l.to) / 2.0;
            if middle > from && middle < to {
                l.area = f(&l.area);
            }
        }
        while self.layers.last().is_some_and(|l| l.area.is_empty()) {
            self.layers.pop();
        }
        while self.layers.first().is_some_and(|l| l.area.is_empty()) {
            self.layers.remove(0);
        }
    }

    pub(crate) fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// Cross-section at a height.
    pub fn section(&self, z: f64) -> &[Area] {
        self.layers.iter().find(|l| z >= l.from && z < l.to).map_or(&[], |l| &l.area)
    }

    /// Cubic millimetres.
    pub fn volume(&self) -> f64 {
        let of = |l: &Layer| (l.to - l.from) * l.area.iter().map(Area::size).sum::<f64>();
        self.layers.iter().map(of).sum()
    }

    pub(crate) fn boundary(&self) -> Boundary {
        Boundary::of(self)
    }

    /// A point where the solid only touches itself along an edge, if there is
    /// one. No CAD program accepts that and no printer can make it.
    pub fn flaw(&self) -> Option<[f64; 3]> {
        self.boundary().flaw()
    }

    /// Number of separate bodies.
    pub fn bodies(&self) -> usize {
        self.boundary().shells().len()
    }

    /// Lowest and highest corner of the box around it.
    pub fn bounds(&self) -> Option<([f64; 3], [f64; 3])> {
        let corners = self.layers.iter().flat_map(|l| &l.area).map(Area::bounds).flat_map(|r| [r.min, r.max]);
        let r = nihilo_geom::Rect::around(corners)?;
        let (low, high) = (self.layers.first()?.from, self.layers.last()?.to);
        Some(([r.min.0, r.min.1, low], [r.max.0, r.max.1, high]))
    }
}
