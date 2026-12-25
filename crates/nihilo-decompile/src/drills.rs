//! Whether holes and copper belong together: number formats that a drill file does
//! not state, files with another origin, mirrored and foreign ones.

use crate::excellon::{Format, Hole, read_as};
use crate::geometry::distance;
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
        near.iter().any(|i| distance(self.at[*i], p) <= NEAR_MM)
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
            if let Some(q) = near.iter().map(|i| self.at[*i]).min_by(|a, b| distance(*a, p).total_cmp(&distance(*b, p))) {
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

/// What made the holes of a file fit.
#[derive(Clone, Copy)]
enum Correction {
    Format(Format),
    Shift(Point),
}

/// Brings the holes of all files onto the copper, or says why that cannot be.
pub fn fit(files: &mut [DrillFile], copper: [&Image; 2], inner: &[&Image], notes: &mut Diags) -> Result<(), Diags> {
    let spots = Spots::new(&[&copper, inner].concat());
    if spots.at.is_empty() {
        return Ok(());
    }
    let mut errors = Diags::default();
    let mut correction = None;
    for f in files.iter_mut() {
        let plated = |holes: &[Hole]| holes.iter().filter(|h| h.plated != Some(false)).cloned().collect::<Vec<Hole>>();
        let holes = plated(&f.holes);
        if holes.is_empty() || spots.share(holes.iter()) >= 0.5 {
            continue;
        }
        if let Some((text, format)) = &f.guessed
            && let Some((other, format, found)) = other_format(text, *format, &spots)
        {
            notes.push(Diag::warning(
                "D007",
                format!("`{}` does not state how its numbers are meant; read as {found} they fit the copper", f.name),
            ));
            f.holes = other.into_iter().map(|h| Hole { span: f.span, ..h }).collect();
            correction = Some(Correction::Format(format));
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
                correction = Some(Correction::Shift(by));
            }
            // Boards for test may really have holes beside pads.
            None if holes.len() < ENOUGH => notes.push(Diag::warning("D007", format!("the holes in `{}` do not meet the pads", f.name))),
            None => errors.push(
                Diag::error("D007", format!("the holes in `{}` do not fit the copper: most of them meet no pad", f.name))
                    .help("check that all files belong to the same board and the same version of it"),
            ),
        }
    }
    // Holes without copper cannot be compared; the same program wrote them.
    for f in files.iter_mut().filter(|f| f.holes.iter().all(|h| h.plated == Some(false))) {
        match (correction, &f.guessed) {
            (Some(Correction::Format(format)), Some((text, _))) => {
                f.holes = read_as(text, Some(format)).holes.into_iter().map(|h| Hole { plated: Some(false), span: f.span, ..h }).collect();
            }
            (Some(Correction::Shift(by)), _) => f.holes = f.holes.iter().map(|h| moved(h, by)).collect(),
            _ => {}
        }
    }
    if errors.0.is_empty() { one_side_off(files, copper) } else { Err(errors) }
}

/// Holes of one size that overlap in a straight row are a slot, written by a program that
/// knows none.
pub fn slots(holes: Vec<Hole>) -> Vec<Hole> {
    let mut grid = Grid::new(2.0);
    for h in &holes {
        grid.insert(Rect { min: h.from, max: h.from });
    }
    let mut taken = vec![false; holes.len()];
    let mut out = Vec::new();
    for (i, h) in holes.iter().enumerate() {
        if std::mem::replace(&mut taken[i], true) {
            continue;
        }
        let row = overlapping(&holes, &grid, i, &mut taken);
        let far = |from: Point| row.iter().map(|j| holes[*j].from).max_by(|a, b| distance(*a, from).total_cmp(&distance(*b, from)));
        let from = far(h.from).unwrap_or(h.from);
        let to = far(from).unwrap_or(h.to);
        if row.len() > 1 && row.iter().all(|j| nihilo_geom::point_segment(holes[*j].from, from, to) < 0.05) {
            out.push(Hole { from, to, ..h.clone() });
        } else {
            out.extend(row.iter().map(|j| holes[*j].clone()));
        }
    }
    out
}

/// A hole and all that overlap it, or overlap such a one.
fn overlapping(holes: &[Hole], grid: &Grid, first: usize, taken: &mut [bool]) -> Vec<usize> {
    let h = &holes[first];
    let like = |o: &Hole| o.from == o.to && (o.diameter - h.diameter).abs() < 0.01 && o.plated == h.plated && o.span == h.span;
    let mut row = vec![first];
    let mut next = 0;
    while like(h) && next < row.len() {
        let p = holes[row[next]].from;
        for j in grid.near(&Rect { min: p, max: p }.grown(h.diameter)) {
            if !taken[j] && like(&holes[j]) && distance(p, holes[j].from) < 0.95 * h.diameter {
                taken[j] = true;
                row.push(j);
            }
        }
        next += 1;
    }
    row
}

/// Reads the text with other formats until the holes meet pads.
fn other_format(text: &str, format: Format, spots: &Spots) -> Option<(Vec<Hole>, Format, String)> {
    let others = [format.mm, if format.mm == 1.0 { 25.4 } else { 1.0 }];
    let formats = others.iter().flat_map(|mm| {
        let leading = (2..=6).map(|fraction| Format { mm: *mm, whole: 3, fraction, trailing_omitted: false });
        let trailing = (1..=4).map(|whole| Format { mm: *mm, whole, fraction: 3, trailing_omitted: true });
        leading.chain(trailing)
    });
    let mut best: Option<(f64, Vec<Hole>, Format, String)> = None;
    for f in formats {
        let holes = read_as(text, Some(f)).holes;
        let share = spots.share(holes.iter().filter(|h| h.plated != Some(false)));
        if share > 0.8 && best.as_ref().is_none_or(|(b, ..)| share > *b) {
            let digits = if f.trailing_omitted {
                format!("{} digits before the point", f.whole)
            } else {
                format!("{} digits after the point", f.fraction)
            };
            best = Some((share, holes, f, format!("{} with {digits}", if f.mm == 1.0 { "millimetres" } else { "inches" })));
        }
    }
    best.map(|(_, holes, format, name)| (holes, format, name))
}

/// One layer may be mirrored or belong to another board.
fn one_side_off(files: &[DrillFile], copper: [&Image; 2]) -> Result<(), Diags> {
    let holes = || files.iter().flat_map(|f| &f.holes).filter(|h| h.plated == Some(true) && h.span.is_none());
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{excellon, gerber};
    use std::fmt::Write;

    const PLACES: [Point; 7] = [(3.0, 4.0), (10.16, 4.0), (25.4, 12.7), (31.123, 40.0), (7.5, 33.02), (18.0, 21.0), (40.64, 8.5)];

    /// Pads of 1.5 mm, those of the bottom mirrored if wanted.
    fn copper(mirrored: bool) -> Image {
        let mut file = String::from("%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1.5*%\nD10*\n");
        for (x, y) in PLACES {
            let x = if mirrored { 50.0 - x } else { x };
            let _ = writeln!(file, "X{}Y{}D03*", (x * 1e6) as i64, (y * 1e6) as i64);
        }
        gerber::read(&(file + "M02*\n"))
    }

    /// A drill file whose numbers `write` makes of millimetres.
    fn drill(head: &str, by: Point, write: &dyn Fn(f64) -> String) -> DrillFile {
        let mut text = format!("{head}T1\n");
        for (x, y) in PLACES {
            let _ = writeln!(text, "X{}Y{}", write(x + by.0), write(y + by.1));
        }
        let read = excellon::read(&(text.clone() + "M30\n"));
        let guessed = read.guessed.then_some((text, read.format));
        DrillFile { name: "holes.drl".into(), holes: read.holes, span: None, guessed }
    }

    fn all_fit(files: &[DrillFile]) -> bool {
        files.iter().all(|f| f.holes.len() == 7 && f.holes.iter().zip(PLACES).all(|(h, p)| distance(h.from, p) < 0.01))
    }

    #[test]
    fn formats_that_nobody_states() {
        let digits = |v: f64, factor: f64, width: usize| format!("{:0width$}", (v * factor).round() as i64);
        // Thousandths of a millimetre, hundredths, ten-thousandths of an inch with the
        // zeros at the end left out.
        let ways: [(&str, &dyn Fn(f64) -> String); 3] = [
            ("M48\nMETRIC\nT1C0.6\n%\n", &|v| digits(v, 1000.0, 1)),
            ("M48\nT1C0.6\n%\n", &|v| digits(v, 1000.0, 6)),
            ("M48\nINCH\nT1C0.024\n%\n", &|v| digits(v / 25.4, 10_000.0, 6).trim_end_matches('0').to_string()),
        ];
        for (head, write) in ways {
            let mut files = [drill(head, (0.0, 0.0), write)];
            let mut notes = Diags::default();
            fit(&mut files, [&copper(false), &copper(false)], &[], &mut notes).unwrap();
            assert!(all_fit(&files), "{head}: {:?}\n{notes:?}", files[0].holes);
        }
    }

    #[test]
    fn slots_of_overlapping_holes() {
        let hole = |x: f64, y: f64, diameter: f64| Hole { from: (x, y), to: (x, y), diameter, plated: None, function: None, span: None };
        let row: Vec<Hole> = [0.0, 1.2, 0.6].map(|x| hole(x, 5.0, 1.0)).into();
        let corner: Vec<Hole> = [(10.0, 0.0), (10.6, 0.0), (10.6, 0.6)].map(|(x, y)| hole(x, y, 1.0)).into();
        // Two sizes, and neighbours that do not touch.
        let others = vec![hole(20.0, 0.0, 1.0), hole(20.6, 0.0, 0.6), hole(30.0, 0.0, 1.0), hole(31.0, 0.0, 1.0)];
        let found = slots([row, corner.clone(), others.clone()].concat());
        assert_eq!(found.len(), 8, "{found:?}");
        assert_eq!((found[0].from.0.min(found[0].to.0), found[0].from.0.max(found[0].to.0), found[0].diameter), (0.0, 1.2, 1.0));
        assert_eq!(found[1..], [corner, others].concat());
    }

    #[test]
    fn another_origin() {
        let decimal = |v: f64| format!("{v:.3}");
        let head = "M48\nMETRIC\nT1C0.6\n%\n";
        let plated = drill(head, (100.0, -20.5), &decimal);
        let mut bare = drill(head, (100.0, -20.5), &decimal);
        bare.holes.iter_mut().for_each(|h| h.plated = Some(false));
        let mut files = [plated, bare];
        let mut notes = Diags::default();
        fit(&mut files, [&copper(false), &copper(false)], &[], &mut notes).unwrap();
        assert!(all_fit(&files), "{:?}", files[1].holes);
        assert_eq!(notes.0.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(), ["D007"]);
    }

    #[test]
    fn mirrored_and_foreign_files() {
        let decimal = |v: f64| format!("{v:.3}");
        let mut files = [drill("M48\nMETRIC\nT1C0.6\n%\n", (0.0, 0.0), &decimal)];
        files[0].holes.iter_mut().for_each(|h| h.plated = Some(true));
        let refused = fit(&mut files, [&copper(false), &copper(true)], &[], &mut Diags::default()).unwrap_err();
        assert!(refused.0[0].message.contains("bottom"), "{refused:?}");
        let odd = |v: f64| format!("{:.3}", (v * 7.3) % 40.0);
        let mut files = [drill("M48\nMETRIC\nT1C0.6\n%\n", (0.0, 0.0), &odd)];
        assert_eq!(fit(&mut files, [&copper(false), &copper(false)], &[], &mut Diags::default()).unwrap_err().0[0].code, "D007");
    }
}
