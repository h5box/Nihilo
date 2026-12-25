//! The shape of the board.

use crate::edges::{self, FIT_MM};
use crate::excellon::Hole;
use crate::geometry::{distance, signed_area, trace};
use crate::gerber::{Form, Image};
use nihilo_geom::{Point, Rect, Shape, TOLERANCE_MM, area, bounds, contains, grow, subtract, union};
use nihilo_ir::{BoardSpec, Corner, Cutout, Diag, Diags, Polygon};

/// Pens that redraw the outline, in mm: gaps in it may be as wide as the pen.
const PENS: [f64; 3] = [0.05, 0.3, 1.0];
/// Smaller closed lines are letters and marks.
const SMALLEST_BOARD_MM2: f64 = 20.0;
const SMALLEST_CUTOUT_MM2: f64 = 0.2;
/// Widest border that programs draw inside of the edge to keep copper away.
const KEEPOUT_MM: f64 = 2.0;

/// The board as `board { }` can say it. Coordinates are those of the files.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub min: Point,
    pub width: f64,
    pub height: f64,
    pub corner: f64,
    /// Another outline within this rectangle, counted from its lower left corner; else empty.
    pub corners: Vec<Corner>,
    /// Pieces milled out of it, counted from there, too.
    pub cutouts: Vec<Cutout>,
    /// Round openings that only the outline shows, no drill file.
    pub holes: Vec<Hole>,
}

impl Outline {
    /// The line around the board, where the files have it.
    pub fn ring(&self) -> Vec<Point> {
        let there = |p: Point| (p.0 + self.min.0, p.1 + self.min.1);
        if self.corners.is_empty() {
            let middle = (self.width / 2.0, self.height / 2.0);
            return Shape::rect(middle, (self.width, self.height), 0.0, self.corner).polygon(TOLERANCE_MM).into_iter().map(there).collect();
        }
        let spec = BoardSpec { outline: self.corners.clone(), ..BoardSpec::default() };
        nihilo_geom::edge::polygon(&spec).outer.into_iter().map(there).collect()
    }
}

/// What a closed line goes around.
struct Face {
    inside: Vec<Polygon>,
    /// Areas that lines divide it into.
    parts: usize,
}

impl Face {
    fn area(&self) -> f64 {
        area(&self.inside)
    }
}

/// Everything closed in a drawing, the largest first.
fn faces(image: &Image, pen: f64) -> Vec<Face> {
    let drawn: Vec<Polygon> = image
        .objects
        .iter()
        .flat_map(|o| match &o.form {
            Form::Stroke(e, _) => trace(e, pen),
            Form::Region(_) => grow(&o.area, pen / 2.0),
            Form::Flash(_) => Vec::new(),
        })
        .collect();
    let mut out: Vec<Face> = union(&drawn, &[])
        .into_iter()
        .map(|p| Face { parts: p.holes.len(), inside: grow(&[p.outer.into()], -pen / 2.0) })
        .filter(|f| f.area() > SMALLEST_CUTOUT_MM2)
        .collect();
    out.sort_by(|a, b| b.area().total_cmp(&a.area()));
    out
}

/// Area inside the largest closed line, in square millimetres.
pub fn largest_ring(image: &Image) -> f64 {
    faces(image, PENS[0]).first().map_or(0.0, Face::area)
}

/// The board without its cut-outs, as the outline draws it. None if that is not a closed line.
pub fn board_area(image: &Image) -> Option<Vec<Polygon>> {
    let closed = |pen: &f64| {
        let faces = faces(image, *pen);
        let largest = faces.first().filter(|f| f.area() > SMALLEST_BOARD_MM2)?;
        let cut: Vec<Polygon> = faces.iter().skip(1).filter(|f| nested(f, largest)).flat_map(|f| f.inside.clone()).collect();
        Some(subtract(&largest.inside, &cut))
    };
    PENS.iter().find_map(closed)
}

/// One closed line that goes around everything else in the drawing.
pub fn is_outline(image: &Image) -> bool {
    let lines = image.objects.iter().all(|o| matches!(o.form, Form::Stroke(..)));
    if !lines || image.objects.len() > 5000 {
        return false;
    }
    let faces = faces(image, PENS[0]);
    let drawn: Vec<Polygon> = image.objects.iter().flat_map(|o| o.area.iter().cloned()).collect();
    let (Some(first), Some(all)) = (faces.first(), bounds(&drawn)) else { return false };
    let own = bounds(&first.inside).unwrap_or(all);
    let reach = |a: Point, b: Point| (a.0 - b.0).abs().max((a.1 - b.1).abs());
    first.area() > SMALLEST_BOARD_MM2 && reach(own.min, all.min) < 1.0 && reach(own.max, all.max) < 1.0
}

/// Finds the board among the closed lines of the outline. `copper` is the copper of
/// both sides; `pads` are points that lie on the board.
pub fn find(image: Option<&Image>, copper: Rect, pads: &[Point], holes: &[Hole], notes: &mut Diags) -> Result<Outline, Diags> {
    let guess = |r: Rect| Outline {
        min: r.min,
        width: r.max.0 - r.min.0,
        height: r.max.1 - r.min.1,
        corner: 0.0,
        corners: Vec::new(),
        cutouts: Vec::new(),
        holes: Vec::new(),
    };
    let Some(image) = image.filter(|i| !i.objects.is_empty()) else {
        return Ok(guess(copper.grown(0.5)));
    };
    let is_board = |f: &Face| f.area() > SMALLEST_BOARD_MM2 && (pads.is_empty() || pads.iter().any(|p| contains(&f.inside, *p)));
    let drawn = PENS.iter().map(|pen| (*pen, faces(image, *pen))).find(|(_, f)| f.iter().any(is_board));
    let Some((pen, faces)) = drawn else {
        let lines = bounds(&image.objects.iter().flat_map(|o| o.area.iter().cloned()).collect::<Vec<_>>());
        notes.push(
            Diag::warning("D008", "the outline is not a closed line; the board is taken as the rectangle around it")
                .help("compare `size` in the source with the board, or repair the outline"),
        );
        return Ok(guess(lines.unwrap_or(copper)));
    };
    if pen > PENS[0] {
        notes.push(Diag::warning("D008", format!("the outline has gaps of up to {pen} mm, which were closed")));
    }
    let boards: Vec<&Face> = faces.iter().filter(|f| is_board(f)).collect();
    let board = one_board(&boards, pads, notes)?;
    let r = bounds(&board.inside).expect("a face is not empty");
    let mut outline = guess(r);
    let ring = &board.inside[0].outer;
    match rounded(ring, r) {
        Some(corner) => outline.corner = corner,
        None => {
            match edges::corners(ring) {
                Some((min, mut spec)) => {
                    if edges::milled(&mut spec) {
                        notes.push(Diag::note(
                            "D008",
                            "sharp inner corners of the outline get the radius of the cutter, as they had on the board",
                        ));
                    }
                    let narrow = nihilo_geom::edge::unmilled(&spec);
                    if !narrow.is_empty() {
                        let at = narrow.iter().map(|i| format!("{}, {} mm", spec.outline[*i].x_mm, spec.outline[*i].y_mm));
                        let text = format!(
                            "the outline has inner corners with less room than the cutter of 1 mm needs: {}",
                            at.collect::<Vec<_>>().join("; ")
                        );
                        notes.push(Diag::warning("D008", text).help(
                            "the source has them as drawn, and `nihilo check` refuses them (C030): widen them, or leave a corner out",
                        ));
                    }
                    (outline.min, outline.width, outline.height) = (min, spec.width_mm, spec.height_mm);
                    outline.corners = spec.outline;
                }
                None => notes.push(
                    Diag::warning("D008", "lines and arcs do not describe this outline; the source holds the rectangle around it")
                        .help("change the outline in the files for the factory before you order, or accept the larger board"),
                ),
            }
        }
    }
    if board.parts > 1 {
        let text = format!("lines divide the outline into {} areas, as in a panel; the board is taken as a whole", board.parts);
        notes.push(Diag::warning("D008", text).help("give the files of a single board if this is a panel"));
    }
    let mut cut = Vec::new();
    for f in faces.iter().filter(|f| !std::ptr::eq(*f, board) && nested(f, board)) {
        let hole = disc(&f.inside[0].outer);
        let drilled = |h: &Hole| hole.as_ref().is_some_and(|c| distance(h.from, c.from) < 0.1);
        match &hole {
            Some(_) if holes.iter().any(drilled) => {}
            Some(h) => outline.holes.push(h.clone()),
            None => match edges::cutout(&f.inside[0].outer, rounded).filter(|c| c.w_mm.min(c.h_mm) >= Cutout::CUTTER_MM) {
                Some(c) => {
                    let c = Cutout { x_mm: c.x_mm - outline.min.0, y_mm: c.y_mm - outline.min.1, ..c };
                    if c.corner_mm < Cutout::CUTTER_MM / 2.0 - 0.001 {
                        let text = format!(
                            "the sharp corners of the cut-out at {:.1}, {:.1} get the radius of the cutter, as they had on the board",
                            c.x_mm, c.y_mm
                        );
                        notes.push(Diag::note("D008", text));
                    }
                    outline.cutouts.push(c);
                }
                None => cut.push(place(&f.inside, outline.min)),
            },
        }
    }
    if !cut.is_empty() {
        notes.push(
            Diag::warning(
                "D008",
                format!("the board has cut-outs that are no circle, slot or rectangle of 1 mm or more: {}", cut.join(", ")),
            )
            .help("the source leaves them out; draw them into the outline of the new files if they are needed"),
        );
    }
    Ok(outline)
}

fn nested(inner: &Face, outer: &Face) -> bool {
    inner.inside[0].outer.iter().all(|p| contains(&outer.inside, *p))
}

/// Of closed lines with pads inside, largest first, the one that is the edge of
/// the board.
fn one_board<'a>(boards: &[&'a Face], pads: &[Point], notes: &mut Diags) -> Result<&'a Face, Diags> {
    let several = |n: usize| -> Diags {
        Diag::error("D008", format!("the files hold {n} boards beside each other"))
            .help("give the files of a single board, not of the panel; most programs can write them without the panel")
            .into()
    };
    let within = |f: &Face| pads.iter().filter(|p| contains(&f.inside, **p)).count();
    let apart: Vec<&&Face> = boards.iter().filter(|b| !boards.iter().any(|o| o.area() > b.area() && nested(b, o))).collect();
    if apart.len() > 1 {
        return Err(several(apart.len()));
    }
    let mut board = *apart[0];
    loop {
        let on_it = within(board);
        let inner: Vec<&&Face> = boards.iter().filter(|b| b.area() < board.area() && nested(b, board)).collect();
        if let Some(smaller) = inner.iter().find(|b| on_it > 0 && within(b) == on_it) {
            let (own, other) = (extent(board), extent(smaller));
            let gap = (other.min.0 - own.min.0).max(own.max.0 - other.max.0);
            // A line close to the edge says how near copper may come; one far
            // around the board is the frame of a drawing.
            let frame = gap > KEEPOUT_MM;
            let size = |r: Rect| format!("{:.2} x {:.2} mm", r.max.0 - r.min.0, r.max.1 - r.min.1);
            let taken = if frame { "smaller" } else { "larger" };
            let text =
                format!("two closed lines go around all parts, {} and {}; the {taken} one is taken as the edge", size(other), size(own));
            notes.push(Diag::warning("D008", text).help("compare `size` in the source with the board"));
            if frame {
                board = smaller;
                continue;
            }
        } else if inner.iter().map(|b| within(b)).sum::<usize>() == on_it && on_it > 0 {
            return Err(several(inner.len()));
        }
        return Ok(board);
    }
}

fn extent(f: &Face) -> Rect {
    bounds(&f.inside).expect("a face is not empty")
}

fn place(inside: &[Polygon], origin: Point) -> String {
    let r = bounds(inside).expect("a face is not empty");
    let middle = ((r.min.0 + r.max.0) / 2.0 - origin.0, (r.min.1 + r.max.1) / 2.0 - origin.1);
    format!("{:.1} x {:.1} mm at {:.1}, {:.1}", r.max.0 - r.min.0, r.max.1 - r.min.1, middle.0, middle.1)
}

/// Radius of the corners if the ring is a rectangle with round corners.
fn rounded(ring: &[Point], r: Rect) -> Option<f64> {
    let (w, h) = (r.max.0 - r.min.0, r.max.1 - r.min.1);
    let mut closed = ring.to_vec();
    closed.extend(ring.first());
    let cut = (w * h - signed_area(&closed).abs()).max(0.0);
    let corner = (cut / (4.0 - std::f64::consts::PI)).sqrt();
    let corner = if corner < 2.0 * FIT_MM { 0.0 } else { corner };
    if corner > w.min(h) / 2.0 + FIT_MM {
        return None;
    }
    let centre = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
    let ideal = Shape::rect(centre, (w, h), 0.0, corner.min(w.min(h) / 2.0));
    // Of each line towards the other: bulges and notches both count.
    let ideal = ideal.polygon(0.002);
    // The area of a circle in many corners is a little small; people choose round
    // numbers.
    let round = (corner * 20.0).round() / 20.0;
    let corner = if (round - corner).abs() < 0.01 { round } else { corner };
    edges::alike(ring, &ideal).then_some(corner)
}

/// The hole that a closed line draws, if it is a circle.
fn disc(ring: &[Point]) -> Option<Hole> {
    let r = Rect::around(ring.iter().copied())?;
    let (w, h) = (r.max.0 - r.min.0, r.max.1 - r.min.1);
    let c = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
    let round = ring.len() > 8 && ring.iter().all(|p| (distance(*p, c) - w / 2.0).abs() < 0.02 + 0.002 * w);
    (round && (w - h).abs() < 0.05).then_some(Hole { from: c, to: c, diameter: w, plated: Some(false), function: None, span: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(body: &str) -> Image {
        let text = format!("%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\nG75*\n%ADD10C,0.15*%\nD10*\n{body}M02*\n");
        let image = crate::gerber::read(&text);
        assert!(image.problems.is_empty(), "{:?}", image.problems);
        image
    }

    /// Lines through points given in mm; a point with a centre ends an arc.
    fn lines(points: &[(f64, f64, Option<Point>)]) -> String {
        let mut at = (points[0].0, points[0].1);
        let n = |v: f64| (v * 1e6).round() as i64;
        let mut out = format!("G01*\nX{}Y{}D02*\n", n(at.0), n(at.1));
        for (x, y, centre) in &points[1..] {
            out += &match centre {
                None => format!("G01*\nX{}Y{}D01*\n", n(*x), n(*y)),
                Some(c) => format!("G03*\nX{}Y{}I{}J{}D01*\n", n(*x), n(*y), n(c.0 - at.0), n(c.1 - at.1)),
            };
            at = (*x, *y);
        }
        out
    }

    fn rounded_rect(x: f64, y: f64, w: f64, h: f64, r: f64) -> String {
        let (l, b) = (x + r, y + r);
        let (t, i) = (x + w - r, y + h - r);
        lines(&[
            (l, y, None),
            (t, y, None),
            (x + w, b, Some((t, b))),
            (x + w, i, None),
            (t, y + h, Some((t, i))),
            (l, y + h, None),
            (x, i, Some((l, i))),
            (x, b, None),
            (l, y, Some((l, b))),
        ])
    }

    fn square(x: f64, y: f64, size: f64) -> String {
        lines(&[(x, y, None), (x + size, y, None), (x + size, y + size, None), (x, y + size, None), (x, y, None)])
    }

    fn circle(x: f64, y: f64, r: f64) -> String {
        lines(&[(x - r, y, None), (x + r, y, Some((x, y))), (x - r, y, Some((x, y)))])
    }

    fn found(body: &str, pads: &[Point]) -> (Result<Outline, Diags>, Diags) {
        let mut notes = Diags::default();
        let copper = Rect { min: (0.0, 0.0), max: (10.0, 10.0) };
        (find(Some(&image(body)), copper, pads, &[], &mut notes), notes)
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.002
    }

    #[test]
    fn rectangles_with_round_corners() {
        for (w, h, r) in [(50.0, 38.0, 3.0), (20.0, 20.0, 0.0), (10.0, 30.0, 5.0), (12.7, 33.02, 0.5)] {
            let body = if r > 0.0 { rounded_rect(100.0, -80.0, w, h, r) } else { square(100.0, -80.0, w) };
            let (outline, notes) = found(&body, &[(105.0, -75.0)]);
            let o = outline.unwrap();
            assert!(near(o.width, w) && near(o.height, h) && near(o.min.0, 100.0) && near(o.min.1, -80.0), "{o:?}");
            assert!((o.corner - r).abs() < 0.01, "{o:?}");
            assert!(notes.0.is_empty(), "{notes:?}");
        }
    }

    #[test]
    fn what_a_rectangle_cannot_say_is_told() {
        let told = |body: &str| {
            let (outline, notes) = found(body, &[(5.0, 5.0)]);
            let o = outline.unwrap();
            assert!(near(o.width, 30.0) && near(o.height, 30.0), "{o:?}");
            (o, notes.0.iter().map(|n| n.message.clone()).collect::<Vec<_>>().join("\n"))
        };
        let l = lines(&[
            (0.0, 0.0, None),
            (30.0, 0.0, None),
            (30.0, 10.0, None),
            (10.0, 10.0, None),
            (10.0, 30.0, None),
            (0.0, 30.0, None),
            (0.0, 0.0, None),
        ]);
        let corners = |o: &Outline| o.corners.iter().map(|c| (c.x_mm, c.y_mm, c.r_mm)).collect::<Vec<_>>();
        let (o, text) = told(&l);
        // The inner corner is that of the cutter, and this is said.
        assert!(text.contains("cutter"), "{text}");
        let sides = [(0.0, 0.0, 0.0), (30.0, 0.0, 0.0), (30.0, 10.0, 0.0), (10.0, 10.0, 0.5), (10.0, 30.0, 0.0), (0.0, 30.0, 0.0)];
        assert!(corners(&o).len() == 6 && sides.iter().all(|c| corners(&o).contains(c)), "{:?}", corners(&o));
        // One round corner of four, and a notch of a tenth of a millimetre.
        let one = lines(&[
            (0.0, 0.0, None),
            (25.0, 0.0, None),
            (30.0, 5.0, Some((25.0, 5.0))),
            (30.0, 30.0, None),
            (0.0, 30.0, None),
            (0.0, 0.0, None),
        ]);
        let (o, text) = told(&one);
        assert!(text.is_empty() && o.corners.len() == 4 && corners(&o).contains(&(30.0, 0.0, 5.0)), "{:?} {text}", corners(&o));
        let notch = lines(&[
            (0.0, 0.0, None),
            (30.0, 0.0, None),
            (30.0, 30.0, None),
            (0.0, 30.0, None),
            (0.0, 16.0, None),
            (0.1, 15.0, None),
            (0.0, 14.0, None),
            (0.0, 0.0, None),
        ]);
        assert!(corners(&told(&notch).0).iter().any(|c| near(c.0, 0.1) && near(c.1, 15.0)));
        let (o, text) = told(&(square(0.0, 0.0, 30.0) + &square(10.0, 10.0, 4.0) + &circle(20.0, 20.0, 1.6)));
        assert!(text.contains("cutter") && o.cutouts.len() == 1, "{text}");
        let c = o.cutouts[0];
        assert!(near(c.x_mm, 12.0) && near(c.y_mm, 12.0) && near(c.w_mm, 4.0) && near(c.h_mm, 4.0) && c.rot_deg == 0.0, "{c:?}");
        assert!(o.holes.len() == 1 && near(o.holes[0].diameter, 3.2) && near(o.holes[0].from.0, 20.0), "{o:?}");
        let open = lines(&[(0.0, 0.0, None), (30.0, 0.0, None), (30.0, 30.0, None), (0.0, 30.0, None), (0.0, 0.2, None)]);
        assert!(told(&open).1.contains("gaps"));
        let line = lines(&[(15.0, 0.0, None), (15.0, 30.0, None)]);
        assert!(told(&(square(0.0, 0.0, 30.0) + &line)).1.contains("2 areas"));
    }

    /// Two sides of a step meet at a slant that is shorter than the cutter needs: this corner stays as it was drawn
    /// and is named, and the other ones become round all the same.
    #[test]
    fn one_corner_without_room() {
        let points =
            [(0.0, 0.0), (30.0, 0.0), (30.0, 10.0), (20.0, 10.0), (20.0, 20.0), (10.1, 20.0), (10.0, 20.1), (10.0, 30.0), (0.0, 30.0)];
        let line: Vec<_> = points.iter().chain(&points[..1]).map(|p| (p.0, p.1, None)).collect();
        let (outline, notes) = found(&lines(&line), &[(5.0, 5.0)]);
        let o = outline.unwrap();
        let radius = |x: f64, y: f64| o.corners.iter().find(|c| near(c.x_mm, x) && near(c.y_mm, y)).expect("a corner").r_mm;
        assert_eq!((radius(20.0, 10.0), radius(30.0, 10.0)), (0.5, 0.0), "{:?}", o.corners);
        let narrow: Vec<&nihilo_ir::Diag> = notes.0.iter().filter(|n| n.message.contains("less room")).collect();
        assert!(narrow.len() == 1 && narrow[0].code == "D008" && narrow[0].message.contains("20"), "{notes:?}");
        assert!(!narrow[0].message.contains("20, 10 mm"), "{notes:?}");
    }

    #[test]
    fn several_boards() {
        let two = square(0.0, 0.0, 30.0) + &square(40.0, 0.0, 30.0);
        let (both, _) = found(&two, &[(5.0, 5.0), (45.0, 5.0)]);
        assert_eq!(both.unwrap_err().0[0].code, "D008");
        // The second square is part of the drawing, not of the board.
        assert!(near(found(&two, &[(45.0, 5.0)]).0.unwrap().min.0, 40.0));
        // So is a frame around it, but not a line that keeps copper from the edge.
        for (frame, width) in [(square(-10.0, -10.0, 60.0), 30.0), (square(-0.5, -0.5, 31.0), 31.0)] {
            let (outline, notes) = found(&(square(0.0, 0.0, 30.0) + &frame), &[(5.0, 5.0)]);
            assert!(near(outline.unwrap().width, width), "{width}");
            assert!(notes.0[0].message.contains("two closed lines"), "{notes:?}");
        }
        let (panel, _) = found(&(two + &square(-5.0, -5.0, 80.0)), &[(5.0, 5.0), (45.0, 5.0)]);
        assert!(panel.unwrap_err().0[0].message.contains("2 boards"));
    }

    #[test]
    fn outlines_are_recognised() {
        assert!(is_outline(&image(&rounded_rect(0.0, 0.0, 30.0, 20.0, 2.0))));
        assert!(!is_outline(&image(&(square(0.0, 0.0, 30.0) + &square(40.0, 0.0, 30.0)))));
        assert!(!is_outline(&image(&lines(&[(0.0, 0.0, None), (30.0, 0.0, None)]))));
        assert!(!is_outline(&image(&square(0.0, 0.0, 2.0))));
    }
}
