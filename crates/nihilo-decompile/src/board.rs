//! What the files say about the copper of a board, before anybody asks what it is for.

use crate::drills;
use crate::excellon::Hole;
use crate::geometry::distance;
use crate::gerber::Image;
use crate::inner;
use crate::intake::{self, File};
use crate::lands::{self, Lands};
use crate::layers::{self, Layers};
use crate::nets::Nets;
use crate::outline::{self, Outline};
use nihilo_geom::{Point, bounds};
use nihilo_ir::{Diag, Diags, Face, Polygon};

/// Layers, holes, pads and nets in the coordinates of the files.
pub struct Board {
    /// Copper of top and bottom.
    pub copper: [Vec<Polygon>; 2],
    /// Copper between them, from the top downwards.
    pub inner: Vec<Vec<Polygon>>,
    pub holes: Vec<Hole>,
    pub(crate) outline: Outline,
    pub(crate) layers: Layers,
    pub(crate) lands: Lands,
    pub(crate) nets: Nets,
}

impl Board {
    /// `files` by name: Gerber and drill files, alone or in archives.
    pub fn read(files: &[(String, Vec<u8>)]) -> Result<(Board, Diags), Diags> {
        let (files, mut notes) = intake::take(files);
        match Board::from_files(&files, &mut notes) {
            Ok(board) => Ok((board, notes)),
            Err(mut errors) => {
                errors.extend(notes);
                Err(errors)
            }
        }
    }

    pub(crate) fn from_files(files: &[File], notes: &mut Diags) -> Result<Board, Diags> {
        let mut layers = layers::sort(files, notes)?;
        layers.unswap(notes)?;
        let [top, bottom] = &layers.copper;
        let inner: Vec<&Image> = layers.inner.iter().map(|i| &i.image).collect();
        drills::fit(&mut layers.drills, [top, bottom], &inner, notes)?;
        let copper = [top.area(), bottom.area()];
        let Some(extent) = bounds(&copper.concat()) else {
            return Err(Diag::error("D001", "the files for the copper are empty").into());
        };
        let holes = drills::slots(joined(&layers));
        inner::fits(&layers.inner, &holes)?;
        let area = layers.outline.as_ref().and_then(outline::board_area).unwrap_or_else(|| inner::around(&copper.concat()));
        let inner: Vec<Vec<Polygon>> = layers.inner.iter().map(|i| inner::copper(i, &area, notes)).collect();
        let all = std::iter::once(&copper[0]).chain(&inner).chain([&copper[1]]);
        let nets = Nets::new(&all.map(Vec::as_slice).collect::<Vec<_>>(), &holes);
        let lands = lands::find(&layers, &copper, &holes, &nets);
        inner::doubts(&layers.inner, &nets, &holes, &lands.vias, layers.stated, notes);
        let pads: Vec<Point> = lands.pads.iter().map(|l| l.at).collect();
        let outline = outline::find(layers.outline.as_ref(), extent, &pads, &holes, notes)?;
        Ok(Board { copper, inner, holes, outline, layers, lands, nets })
    }

    /// Number of the net whose copper is at a point.
    pub fn net_at(&self, layer: Face, p: Point) -> Option<usize> {
        self.nets.at(layer, p)
    }

    /// Where parts can be soldered: middle, side (None: a plated hole) and net.
    pub fn pads(&self) -> impl Iterator<Item = (Point, Option<Face>, Option<usize>)> + '_ {
        self.lands.pads.iter().map(|l| (l.at, l.hole.is_none().then_some(l.layer), l.net))
    }
}

/// The holes of all files. Some programs write one file for all holes and others
/// for some of them.
fn joined(layers: &Layers) -> Vec<Hole> {
    let mut out: Vec<Hole> = Vec::new();
    let mut grid = nihilo_geom::Grid::new(2.0);
    for h in layers.drills.iter().flat_map(|d| &d.holes) {
        let r = nihilo_geom::Rect { min: h.from, max: h.from };
        let same = |o: &&mut Hole| {
            distance(o.from, h.from) < 0.01 && distance(o.to, h.to) < 0.01 && o.span == h.span && (o.diameter - h.diameter).abs() < 0.05
        };
        let near = grid.near(&r.grown(0.01));
        match near.into_iter().find(|i| same(&&mut out[*i])) {
            Some(i) => {
                let known = &mut out[i];
                known.plated = known.plated.or(h.plated);
                if known.function.is_none() {
                    known.function.clone_from(&h.function);
                }
            }
            None => {
                grid.insert(r);
                out.push(h.clone());
            }
        }
    }
    out
}
