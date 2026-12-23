//! Whether holes and copper belong together: number formats that a drill file does
//! not state, files with another origin, mirrored and foreign ones.

use crate::excellon::{Format, Hole, read_as};
use crate::gerber::{Form, Image};
use crate::layers::{DrillFile, SIDES, side_name};
use nihilo_geom::{Grid, Point, Rect, bounds};
use nihilo_ir::{Diag, Diags};
use std::collections::BTreeMap;

/// How far a hole may be from the middle of its pad.
const NEAR_MM: f64 = 0.06;
/// Fewer holes than this prove nothing.
const ENOUGH: usize = 5;

/// Middles of what is flashed or drawn like a pad.
pub struct Spots {
    at: Vec<Point>,
    grid: Grid,
}

impl Spots {
    pub fn new(images: &[&Image]) -> Spots {
        let mut spots = Spots { at: Vec::new(), grid: Grid::new(2.0) };
        for o in images.iter().flat_map(|i| &i.objects).filter(|o| o.dark) {
            let small = |r: &Rect| (r.max.0 - r.min.0).max(r.max.1 - r.min.1) < 12.0;
            let Some(r) = bounds(&o.area).filter(small) else { continue };
            let middle = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
            let found = match &o.form {
                Form::Flash(p) => [Some(*p), Some(middle)],
                Form::Region(_) => [Some(middle), None],
                Form::Stroke(e, _) => [(e.from == e.to || e.arc.is_none()).then_some(middle), None],
            };
            for p in found.into_iter().flatten() {
                spots.grid.insert(Rect { min: p, max: p });
                spots.at.push(p);
            }
        }
        spots
    }

    fn hit(&self, p: Point) -> bool {
        let near = self.grid.near(&Rect { min: p, max: p }.grown(NEAR_MM));
        near.iter().any(|i| crate::geometry::distance(self.at[*i], p) <= NEAR_MM)
    }

    /// Share of the holes that sit in the middle of a pad.
    fn share<'a>(&self, holes: impl Iterator<Item = &'a Hole>) -> f64 {
        let (mut n, mut hit) = (0, 0);
        for h in holes {
            n += 1;
            hit += usize::from(self.hit(middle(h)));
        }
        if n == 0 { 1.0 } else { hit as f64 / n as f64 }
    }

    /// The shift that brings most holes onto pads.
    fn shift(&self, holes: &[&Hole]) -> Option<(Point, f64)> {
        const CELL: f64 = 0.05;
        let mut votes: BTreeMap<(i64, i64), usize> = BTreeMap::new();
        for h in holes.iter().step_by(1 + holes.len() / 100) {
            for p in &self.at {
                let d = (p.0 - middle(h).0, p.1 - middle(h).1);
                *votes.entry(((d.0 / CELL).round() as i64, (d.1 / CELL).round() as i64)).or_default() += 1;
            }
        }
        // Of equal votes the smallest shift.
        let (cell, _) = votes.iter().max_by_key(|(c, n)| (**n, std::cmp::Reverse(c.0.abs() + c.1.abs())))?;
        let by = (cell.0 as f64 * CELL, cell.1 as f64 * CELL);
        let shifted: Vec<Hole> = holes.iter().map(|h| moved(h, by)).collect();
        // The cell is coarse: the mean of the rest makes it exact.
        let mut rest = (0.0, 0.0, 0.0);
        for h in &shifted {
            let p = middle(h);
            let near = self.grid.near(&Rect { min: p, max: p }.grown(NEAR_MM));
            if let Some(q) = near
                .iter()
                .map(|i| self.at[*i])
                .min_by(|a, b| crate::geometry::distance(*a, p).total_cmp(&crate::geometry::distance(*b, p)))
            {
                rest = (rest.0 + q.0 - p.0, rest.1 + q.1 - p.1, rest.2 + 1.0);
            }
        }
        let n = f64::max(rest.2, 1.0);
        let by = (by.0 + rest.0 / n, by.1 + rest.1 / n);
        let shifted: Vec<Hole> = holes.iter().map(|h| moved(h, by)).collect();
        Some((by, self.share(shifted.iter())))
    }
}

fn middle(h: &Hole) -> Point {
    ((h.from.0 + h.to.0) / 2.0, (h.from.1 + h.to.1) / 2.0)
}

fn moved(h: &Hole, by: Point) -> Hole {
    let add = |p: Point| (p.0 + by.0, p.1 + by.1);
    Hole { from: add(h.from), to: add(h.to), ..h.clone() }
}

/// Brings the holes of all files onto the copper, or says why that cannot be.
pub fn fit(files: &mut [DrillFile], copper: [&Image; 2], notes: &mut Diags) -> Result<(), Diags> {
    let spots = Spots::new(&copper);
    if spots.at.is_empty() {
        return Ok(());
    }
    let mut errors = Diags::default();
    for f in files.iter_mut() {
        let plated = |holes: &[Hole]| holes.iter().filter(|h| h.plated != Some(false)).cloned().collect::<Vec<Hole>>();
        let holes = plated(&f.holes);
        if holes.is_empty() || spots.share(holes.iter()) >= 0.5 {
            continue;
        }
        if let Some((text, format)) = &f.guessed
            && let Some((other, found)) = other_format(text, *format, &spots)
        {
            notes.push(Diag::warning(
                "D007",
                format!("`{}` does not state how its numbers are meant; read as {found} they fit the copper", f.name),
            ));
            f.holes = other;
            continue;
        }
        let holes: Vec<&Hole> = holes.iter().collect();
        match spots.shift(&holes).filter(|(_, share)| *share > 0.9 && holes.len() >= ENOUGH) {
            Some((by, _)) => {
                notes.push(Diag::warning(
                    "D007",
                    format!("the holes in `{}` were shifted by {:.3}, {:.3} mm, which brings them onto their pads", f.name, by.0, by.1),
                ));
                f.holes = f.holes.iter().map(|h| moved(h, by)).collect();
            }
            // Boards for test may really have holes beside pads.
            None if holes.len() < ENOUGH => notes.push(Diag::warning("D007", format!("the holes in `{}` do not meet the pads", f.name))),
            None => errors.push(
                Diag::error("D007", format!("the holes in `{}` do not fit the copper: most of them meet no pad", f.name))
                    .help("check that all files belong to the same board and the same version of it"),
            ),
        }
    }
    if errors.0.is_empty() { one_side_off(files, copper) } else { Err(errors) }
}

/// Reads the text with other formats until the holes meet pads.
fn other_format(text: &str, format: Format, spots: &Spots) -> Option<(Vec<Hole>, String)> {
    let others = [format.mm, if format.mm == 1.0 { 25.4 } else { 1.0 }];
    let formats = others.iter().flat_map(|mm| {
        let leading = (2..=6).map(|fraction| Format { mm: *mm, whole: 3, fraction, trailing_omitted: false });
        let trailing = (1..=4).map(|whole| Format { mm: *mm, whole, fraction: 3, trailing_omitted: true });
        leading.chain(trailing)
    });
    let mut best: Option<(f64, Vec<Hole>, String)> = None;
    for f in formats {
        let holes = read_as(text, Some(f)).holes;
        let share = spots.share(holes.iter().filter(|h| h.plated != Some(false)));
        if share > 0.8 && best.as_ref().is_none_or(|(b, ..)| share > *b) {
            let digits = if f.trailing_omitted {
                format!("{} digits before the point", f.whole)
            } else {
                format!("{} digits after the point", f.fraction)
            };
            best = Some((share, holes, format!("{} with {digits}", if f.mm == 1.0 { "millimetres" } else { "inches" })));
        }
    }
    best.map(|(_, holes, name)| (holes, name))
}

/// One layer may be mirrored or belong to another board.
fn one_side_off(files: &[DrillFile], copper: [&Image; 2]) -> Result<(), Diags> {
    let holes = || files.iter().flat_map(|f| &f.holes).filter(|h| h.plated == Some(true));
    if holes().count() < ENOUGH {
        return Ok(());
    }
    let shares = copper.map(|c| Spots::new(&[c])).map(|s| (s.at.len(), s.share(holes())));
    for i in 0..2 {
        let (own, other) = (shares[i], shares[1 - i]);
        if own.0 >= ENOUGH && own.1 < 0.1 && other.1 > 0.8 {
            let text =
                format!("the copper of the {} does not fit the holes, that of the {} does", side_name(SIDES[i]), side_name(SIDES[1 - i]));
            return Err(Diag::error("D007", text)
                .help("the file may be mirrored, or belong to another board; write it again without mirroring")
                .into());
        }
    }
    Ok(())
}
