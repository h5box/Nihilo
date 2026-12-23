//! What the files say about the copper of a board, before anybody asks what it is for.

use crate::excellon::Hole;
use crate::intake;
use crate::layers::{self, Layers};
use crate::nets::Nets;
use nihilo_geom::Point;
use nihilo_ir::{Diags, Layer, Polygon};

/// Layers, holes and nets in the coordinates of the files.
pub struct Board {
    /// Copper of top and bottom.
    pub copper: [Vec<Polygon>; 2],
    pub holes: Vec<Hole>,
    pub(crate) layers: Layers,
    pub(crate) nets: Nets,
}

impl Board {
    /// `files` by name: Gerber and drill files, alone or in archives.
    pub fn read(files: &[(String, Vec<u8>)]) -> Result<(Board, Diags), Diags> {
        let (files, mut notes) = intake::take(files);
        let (layers, more) = layers::sort(&files)?;
        notes.extend(more);
        let copper = [layers.copper[0].area(), layers.copper[1].area()];
        let holes: Vec<Hole> = layers.drills.iter().flat_map(|d| d.holes.iter().cloned()).collect();
        let nets = Nets::new([&copper[0], &copper[1]], &holes);
        Ok((Board { copper, holes, layers, nets }, notes))
    }

    /// Number of the net whose copper is at a point.
    pub fn net_at(&self, layer: Layer, p: Point) -> Option<usize> {
        self.nets.at(layer, p)
    }
}
