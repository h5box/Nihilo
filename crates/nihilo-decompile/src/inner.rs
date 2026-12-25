//! Copper inside of the board: its order, planes drawn as what is missing from them, and
//! which layers a hole joins.

use crate::excellon::Hole;
use crate::geometry::distance;
use crate::gerber::{Form, Image};
use crate::nets::Nets;
use nihilo_geom::{Grid, Point, Rect, area, bounds, subtract};
use nihilo_ir::{Diag, Diags, Polygon};
use std::collections::BTreeSet;

/// Fewer pads or holes than this prove nothing.
const ENOUGH: usize = 5;

/// What a file says about its place inside of the board. The number counts from the top, in
/// most programs from 2 and in some from 1; 0: there is none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Inside {
    pub number: u32,
    /// `.GP1`: planes have numbers of their own, which do not tell what lies between them.
    pub plane: bool,
}

pub struct Inner {
    pub name: String,
    pub inside: Inside,
    pub image: Image,
}

/// Layers of copper that a hole goes through, the first being 0. None: all.
pub type Span = Option<(usize, usize)>;

/// Whether a hole joins a layer. `last` is the one at the bottom.
pub fn reaches(h: &Hole, layer: usize) -> bool {
    h.span.is_none_or(|(a, b)| (a..=b).contains(&layer))
}

/// Whether nothing is missing among the layers inside. `stated` is how many the board has,
/// where a file tells.
pub fn complete(inner: &[Inner], stated: Option<usize>) -> Result<(), Diags> {
    let refuse = |what: String| {
        let help = "give the files of all layers inside of the board; without one of them the list of nets would be wrong";
        Err(Diag::error("D005", what).help(help).into())
    };
    if let Some(stated) = stated.filter(|n| *n > 2 && *n != inner.len() + 2) {
        return refuse(format!("the files are of a board with {stated} layers of copper, and of those inside there are {}", inner.len()));
    }
    for plane in [false, true] {
        let numbers: Vec<u32> = inner.iter().map(|i| i.inside).filter(|i| i.plane == plane).map(|i| i.number).collect();
        if let Some(pair) = numbers.windows(2).find(|w| w[0] > 0 && w[1] > w[0] + 1) {
            return refuse(format!("the layers of copper inside of the board jump from number {} to {}", pair[0], pair[1]));
        }
    }
    Ok(())
}

/// Whether it is known which layer lies above which.
pub fn in_order(inner: &[Inner]) -> bool {
    inner.len() < 2 || inner.iter().all(|i| i.inside.number > 0 && i.inside.plane == inner[0].inside.plane)
}

/// The copper of a layer inside. `board` is the area of the board.
pub fn copper(layer: &Inner, board: &[Polygon], notes: &mut Diags) -> Vec<Polygon> {
    let dark = layer.image.area();
    let said = layer.image.attribute("FilePolarity").and_then(|v| Some(v.first()?.eq_ignore_ascii_case("negative")));
    let negative = match said {
        Some(negative) => negative != layer.image.inverted.is_some(),
        None if layer.image.inverted.is_some() => true,
        // Programs with planes draw where they are not. A plane that is drawn itself covers most of the board.
        None if layer.inside.plane && area(&dark) < 0.5 * area(board) => {
            let text = format!("`{}` is taken as a plane of which the file shows what is cut out of it", layer.name);
            notes.push(Diag::warning("D004", text).help("write the files with attributes (Gerber X2), which say so"));
            true
        }
        None => false,
    };
    if negative { subtract(board, &dark) } else { dark }
}

/// A layer that belongs to another board, or is mirrored: its pads lie beside the holes.
pub fn fits(inner: &[Inner], holes: &[Hole]) -> Result<(), Diags> {
    const NEAR_MM: f64 = 0.06;
    let mut grid = Grid::new(2.0);
    let middles: Vec<Point> = holes.iter().map(|h| ((h.from.0 + h.to.0) / 2.0, (h.from.1 + h.to.1) / 2.0)).collect();
    for p in &middles {
        grid.insert(Rect { min: *p, max: *p });
    }
    let on_hole = |p: &Point| grid.near(&Rect { min: *p, max: *p }.grown(NEAR_MM)).iter().any(|i| distance(middles[*i], *p) <= NEAR_MM);
    for layer in inner {
        let pads: Vec<Point> =
            layer.image.objects.iter().filter_map(|o| if let Form::Flash(p) = o.form { Some(p) } else { None }).collect();
        if pads.len() >= ENOUGH && holes.len() >= ENOUGH && pads.iter().filter(|p| on_hole(p)).count() * 10 < pads.len() {
            return Err(Diag::error("D007", format!("the pads of `{}` do not lie on the holes", layer.name))
                .help("the file may be mirrored, or belong to another board; write it again with the others")
                .into());
        }
    }
    Ok(())
}

/// What the nets tell about files that may have been read wrongly or are not there.
pub fn doubts(inner: &[Inner], nets: &Nets, holes: &[Hole], vias: &[usize], stated: Option<usize>, notes: &mut Diags) {
    for (i, layer) in inner.iter().enumerate() {
        let pieces: Vec<usize> = holes.iter().filter(|h| h.plated != Some(false)).flat_map(|h| nets.pieces(i + 1, h)).collect();
        let own: BTreeSet<usize> = pieces.iter().copied().collect();
        if pieces.len() >= ENOUGH && own.len() == pieces.len() {
            let text = format!("the copper of `{}` joins no hole to another", layer.name);
            notes.push(Diag::warning("D004", text).help("if it is a plane, the file shows what is cut out of it and does not say so"));
        }
    }
    if !inner.is_empty() || stated.is_some() {
        return;
    }
    // A via that a track leads to on one side has something to join on the other.
    let ends = |i: &&usize| {
        let h = &holes[**i];
        let ring = |side| {
            let own = nets.pieces(side, h);
            !own.is_empty() && own.iter().all(|p| nets.size(side, *p) < h.diameter + 0.8)
        };
        ring(0) != ring(1)
    };
    let blind = vias.iter().filter(ends).count();
    if blind >= 3 && blind * 5 > vias.len() {
        let text = format!("{blind} of {} vias end at a ring: files for copper inside of the board may be missing", vias.len());
        notes.push(
            Diag::warning("D005", text).help("if the board has more than two layers, give the files of all; the list of nets is wrong"),
        );
    }
}

/// The rectangle around what is drawn on the outside, for boards without an outline.
pub fn around(copper: &[Polygon]) -> Vec<Polygon> {
    let Some(r) = bounds(copper) else { return Vec::new() };
    vec![vec![r.min, (r.max.0, r.min.1), r.max, (r.min.0, r.max.1)].into()]
}
