//! Reads what is written on the silkscreen, as far as its letters are drawn with a
//! pen.
//!
//! Programs draw a text letter by letter and in one go, so that strokes next to each
//! other in the file belong together. Letters are compared with those that Nihilo
//! prints: these are read without a doubt, others only if they look much alike.

use crate::gerber::{Form, Image};
use nihilo_geom::{Point, Rect, font, point_segment, segments};
use nihilo_ir::{Layer, sin_cos_deg};

/// A line of text.
#[derive(Clone, Debug, PartialEq)]
pub struct Writing {
    pub text: String,
    /// Its middle, and its angle as the language counts it.
    pub at: Point,
    pub rot: f64,
    /// Of a capital letter.
    pub height: f64,
    pub layer: Layer,
    /// Every stroke is where our own letters have it.
    pub exact: bool,
    /// What each character may be instead, the likely one first.
    pub readings: Vec<Vec<char>>,
}

type Line = (Point, Point);

/// Strokes that touch each other: a letter, or a part of one.
struct Piece {
    lines: Vec<Line>,
    width: f64,
}

/// Letters are not larger than this, in millimetres.
const MAX_SIZE: f64 = 8.0;
/// A stroke that misses its place by so much of the letter's height is another one.
const EXACT: f64 = 0.02;
/// How much a letter of another program may differ, as [`unlike`] counts.
const LOOSE: f64 = 0.14;

pub fn read(image: &Image, layer: Layer) -> Vec<Writing> {
    let letters = Letters::new();
    let pieces = pieces(image);
    let mut out: Vec<Writing> = Vec::new();
    for run in pieces.chunk_by(|a, b| a.width == b.width && near(a, b)) {
        let read = angles(run).into_iter().flat_map(|a| [a, a + 90.0, a + 180.0, a + 270.0]);
        let read = read.map(|rot| letters.lines(run, rot.rem_euclid(360.0), layer));
        // More letters are better, then exact ones, then those that stand upright.
        let worth = |w: &Vec<Writing>| {
            let count = w.iter().map(|w| w.text.chars().count() * if w.exact { 3 } else { 2 }).sum::<usize>();
            let upright = w.iter().filter(|w| (w.rot + 89.0).rem_euclid(360.0) < 180.0).count();
            (count, upright)
        };
        out.extend(read.rev_max(worth).unwrap_or_default());
    }
    out
}

/// The first of the best.
trait FirstMax: Iterator + Sized {
    fn rev_max<K: Ord>(self, key: impl Fn(&Self::Item) -> K) -> Option<Self::Item> {
        self.fold(None, |best: Option<Self::Item>, x| match &best {
            Some(b) if key(b) >= key(&x) => best,
            _ => Some(x),
        })
    }
}
impl<I: Iterator> FirstMax for I {}

fn bounds(lines: &[Line]) -> Rect {
    Rect::around(lines.iter().flat_map(|l| [l.0, l.1])).expect("a piece has strokes")
}

fn pieces(image: &Image) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut open = false;
    for o in &image.objects {
        let Form::Stroke(edge, width) = &o.form else {
            open = false;
            continue;
        };
        if !o.dark || *width <= 0.0 {
            open = false;
            continue;
        }
        let points = crate::geometry::points(edge);
        for w in points.windows(2) {
            let line = (w[0], w[1]);
            let touches = |p: &Piece| p.width == *width && p.lines.iter().rev().any(|l| segments(l.0, l.1, line.0, line.1) < 0.3 * width);
            match out.last_mut().filter(|p| open && touches(p)) {
                Some(p) => p.lines.push(line),
                None => out.push(Piece { lines: vec![line], width: *width }),
            }
            open = true;
        }
    }
    // Outlines of parts and frames; a run ends where one of them stood.
    out
}

fn small(p: &Piece) -> bool {
    let b = bounds(&p.lines);
    b.max.0 - b.min.0 < MAX_SIZE && b.max.1 - b.min.1 < MAX_SIZE
}

/// Whether two pieces can be neighbours in a text.
fn near(a: &Piece, b: &Piece) -> bool {
    if !small(a) || !small(b) {
        return false;
    }
    let (p, q) = (bounds(&a.lines), bounds(&b.lines));
    let size = |r: Rect| (r.max.0 - r.min.0).max(r.max.1 - r.min.1);
    let gap = |lo: f64, hi: f64| (lo - hi).max(0.0);
    let dx = gap(p.min.0, q.max.0).max(gap(q.min.0, p.max.0));
    let dy = gap(p.min.1, q.max.1).max(gap(q.min.1, p.max.1));
    // The dot of an i is small, its neighbour is not.
    dx.hypot(dy) < 1.5 * size(p).max(size(q)).max(8.0 * a.width)
}

/// Directions of most strokes, from 0 to 90 degrees: letters stand on lines.
fn angles(run: &[Piece]) -> Vec<f64> {
    let mut found: Vec<(f64, f64)> = Vec::new();
    for (a, b) in run.iter().flat_map(|p| &p.lines) {
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        let angle = (b.1 - a.1).atan2(b.0 - a.0).to_degrees().rem_euclid(90.0);
        let off = |x: f64| ((x - angle + 45.0).rem_euclid(90.0) - 45.0).abs();
        match found.iter_mut().find(|f| off(f.0) < 0.3) {
            Some(f) => f.1 += length,
            None => found.push((angle, length)),
        }
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    let whole = |a: f64| if (a - a.round()).abs() < 0.05 { a.round() } else { (a * 100.0).round() / 100.0 };
    found.into_iter().take(3).map(|f| whole(f.0)).collect()
}

/// Everything that can be printed, one capital letter high, from the left edge of
/// its strokes on.
struct Letters {
    glyphs: Vec<(char, Vec<Line>)>,
}

/// Height and base line that a line of text has if its strokes reach so far: from
/// and to in heights of a capital.
const EXTENTS: [(f64, f64); 7] = [
    (0.0, 1.0),
    (0.0, 2.0 / 3.0),
    (-1.0 / 3.0, 2.0 / 3.0),
    (-1.0 / 3.0, 1.0),
    (-1.0 / 6.0, 7.0 / 6.0),
    (0.0, 7.0 / 6.0),
    (-1.0 / 3.0, 7.0 / 6.0),
];

impl Letters {
    fn new() -> Letters {
        let one = |c: char| {
            let lines: Vec<Line> =
                font::strokes(&c.to_string()).iter().flat_map(|l| l.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()).collect();
            let left = bounds(&lines).min.0;
            (c, lines.iter().map(|(a, b)| ((a.0 - left, a.1 + 0.5), (b.0 - left, b.1 + 0.5))).collect())
        };
        Letters { glyphs: ('!'..='~').chain(['µ', 'Ω', '°', '±']).map(one).collect() }
    }

    /// Reads a run as text that is turned by `rot`.
    fn lines(&self, run: &[Piece], rot: f64, layer: Layer) -> Vec<Writing> {
        let (s, c) = sin_cos_deg(-rot);
        let mirror = if layer == Layer::Bottom { -1.0 } else { 1.0 };
        let level = |p: Point| (mirror * (c * p.0 - s * p.1), s * p.0 + c * p.1);
        let board = |p: Point| {
            let (s, c) = sin_cos_deg(rot);
            let p = (mirror * p.0, p.1);
            (c * p.0 - s * p.1, s * p.0 + c * p.1)
        };
        let mut texts: Vec<Vec<Vec<Line>>> = Vec::new();
        for piece in run {
            let lines: Vec<Line> = piece.lines.iter().map(|(a, b)| (level(*a), level(*b))).collect();
            let own = bounds(&lines);
            let Some(text) = texts.last_mut() else {
                texts.push(vec![lines]);
                continue;
            };
            let last = bounds(text.last().expect("a text has letters"));
            let line = bounds(&text.concat());
            let height = (line.max.1 - line.min.1).max(own.max.1 - own.min.1);
            let same_line = own.min.1 < line.max.1 + 0.4 * height && own.max.1 > line.min.1 - 0.4 * height;
            let shared = last.max.0.min(own.max.0) - last.min.0.max(own.min.0);
            let narrow = (last.max.0 - last.min.0).min(own.max.0 - own.min.0);
            if same_line && shared > -1e-9 && shared >= 0.5 * narrow {
                text.last_mut().expect("a text has letters").extend(lines);
            } else if same_line && own.min.0 > last.max.0 && own.min.0 - last.max.0 < 1.3 * height {
                text.push(lines);
            } else {
                texts.push(vec![lines]);
            }
        }
        let read = |cells: &Vec<Vec<Line>>| {
            let (text, height, middle, exact, readings) = self.text(cells)?;
            Some(Writing { text, at: board(middle), rot, height, layer, exact, readings })
        };
        texts.iter().filter_map(read).collect()
    }

    /// Text, height, middle, whether it is exact, and other readings.
    #[allow(clippy::type_complexity)]
    fn text(&self, cells: &[Vec<Line>]) -> Option<(String, f64, Point, bool, Vec<Vec<char>>)> {
        let all = bounds(&cells.concat());
        let mut best: Option<(f64, f64, f64, Vec<Vec<(char, f64, bool)>>)> = None;
        for (low, high) in EXTENTS {
            let height = (all.max.1 - all.min.1) / (high - low);
            let base = all.min.1 - low * height;
            if !(0.4..=MAX_SIZE).contains(&height) {
                continue;
            }
            let read: Option<Vec<_>> = cells.iter().map(|c| self.letter(c, base, height)).collect();
            let Some(read) = read else { continue };
            let off = read.iter().map(|r| r[0].1).sum::<f64>() / cells.len() as f64;
            if best.as_ref().is_none_or(|b| off < b.0 - 1e-9) {
                best = Some((off, height, base, read));
            }
        }
        let (_, height, base, read) = best?;
        let exact = read.iter().all(|r| r[0].2);
        // One stroke, or one letter that nearly fits, may be any drawing.
        let strokes: usize = cells.iter().map(Vec::len).sum();
        if strokes < 3 || cells.len() == 1 && !exact {
            return None;
        }
        let mut text = String::new();
        for (i, r) in read.iter().enumerate() {
            if i > 0 {
                let gap = (bounds(&cells[i]).min.0 - bounds(&cells[i - 1]).max.0) / height;
                if gap > if exact { 0.75 } else { 0.6 } {
                    text.push(' ');
                }
            }
            text.push(r[0].0);
        }
        let middle = if exact {
            // Where the first letter has to be tells where the text has its middle.
            let left = Rect::around(font::strokes(&text).into_iter().flatten()).map_or(0.0, |r| r.min.0);
            (all.min.0 - left * height, base + 0.5 * height)
        } else {
            ((all.min.0 + all.max.0) / 2.0, base + 0.5 * height)
        };
        let readings = read.into_iter().map(|r| r.into_iter().map(|x| x.0).collect()).collect();
        Some((text, height, middle, exact, readings))
    }

    /// What a letter may be, the likeliest first: character, how much it differs, and
    /// whether that is nothing.
    fn letter(&self, lines: &[Line], base: f64, height: f64) -> Option<Vec<(char, f64, bool)>> {
        let left = bounds(lines).min.0;
        let scaled = |p: Point| ((p.0 - left) / height, (p.1 - base) / height);
        let own: Vec<Line> = lines.iter().map(|(a, b)| (scaled(*a), scaled(*b))).collect();
        let size = bounds(&own);
        let mut found: Vec<(char, f64, bool)> = Vec::new();
        for (c, glyph) in &self.glyphs {
            let b = bounds(glyph);
            if (b.min.1 - size.min.1).abs() > 0.2 || (b.max.1 - size.max.1).abs() > 0.2 {
                continue;
            }
            let (.., most) = unlike(&own, glyph);
            if most < EXACT {
                found.push((*c, most, true));
                continue;
            }
            // Others draw the same letters wider or narrower.
            let (w, want) = (size.max.0, b.max.0);
            let ratio = want / w.max(1e-6);
            let fitted: Vec<Line> = if w > 0.1 && want > 0.1 && (0.55..1.8).contains(&ratio) {
                own.iter().map(|(a, b)| ((a.0 * ratio, a.1), (b.0 * ratio, b.1))).collect()
            } else {
                own.clone()
            };
            let (mean, most) = unlike(&fitted, glyph);
            let off = mean + 0.3 * most;
            if off < LOOSE {
                found.push((*c, EXACT + off, false));
            }
        }
        found.sort_by(|a, b| a.1.total_cmp(&b.1));
        (!found.is_empty()).then_some(found)
    }
}

/// How far two drawings are apart: on average and at most.
fn unlike(a: &[Line], b: &[Line]) -> (f64, f64) {
    let side = |a: &[Line], b: &[Line]| {
        let (mut sum, mut most, mut count) = (0.0, 0.0f64, 0.0);
        for (p, q) in a {
            let steps = ((q.0 - p.0).hypot(q.1 - p.1) / 0.08).ceil().max(1.0);
            for k in 0..=steps as usize {
                let t = k as f64 / steps;
                let at = (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1));
                let off = b.iter().map(|l| point_segment(at, l.0, l.1)).fold(f64::INFINITY, f64::min);
                (sum, most, count) = (sum + off, most.max(off), count + 1.0);
            }
        }
        (sum / count, most)
    };
    let (x, y) = (side(a, b), side(b, a));
    (x.0.max(y.0), x.1.max(y.1))
}

/// A designator, if a writing can be one: letters are read as letters and digits as
/// digits, and no other reading is nearly as good.
pub fn designator(w: &Writing) -> Option<String> {
    let kinds: Vec<(Option<char>, Option<char>)> = w
        .readings
        .iter()
        .map(|r| (r.iter().copied().find(char::is_ascii_uppercase), r.iter().copied().find(char::is_ascii_digit)))
        .collect();
    let digits = kinds.iter().rev().take_while(|k| k.1.is_some()).count();
    // `S1` could be read as `51`: the first is always a letter.
    let split = (1..=3).find(|n| n + digits >= kinds.len() && *n < kinds.len() && kinds[..*n].iter().all(|k| k.0.is_some()))?;
    if kinds.len() - split > 4 || w.text.contains(' ') {
        return None;
    }
    let text: String = kinds[..split].iter().filter_map(|k| k.0).chain(kinds[split..].iter().filter_map(|k| k.1)).collect();
    (!text[split..].starts_with('0')).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    /// A silkscreen with texts: text, middle, angle, height.
    fn drawn(texts: &[(&str, Point, f64, f64)], layer: Layer) -> Image {
        let mut file = String::from("%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.15*%\nD10*\n");
        let place = |p: Point, at: Point, rot: f64, height: f64| {
            let q = crate::search::placed(at, rot, layer, (p.0 * height, p.1 * height));
            format!("X{}Y{}", (q.0 * 1e6).round(), (q.1 * 1e6).round())
        };
        for (text, at, rot, height) in texts {
            for line in font::strokes(text) {
                for w in line.windows(2) {
                    let _ = writeln!(file, "{}D02*\n{}D01*", place(w[0], *at, *rot, *height), place(w[1], *at, *rot, *height));
                }
            }
        }
        crate::gerber::read(&(file + "M02*\n"))
    }

    #[test]
    fn reads_what_nihilo_prints() {
        for layer in Layer::ALL {
            let texts = [
                ("SENTINEL v1.0", (20.0, 10.0), 0.0, 1.0),
                ("5V in (max 500 mA)", (5.0, 30.0), 90.0, 1.0),
                ("GND TX RX 3V3", (40.0, 30.0), 180.0, 1.0),
                ("!\"#$%&'()*+,-./0123456789:;<=>?@", (30.0, 50.0), 0.0, 1.2),
                ("ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`", (30.0, 60.0), 37.0, 1.0),
                ("abcdefghijklmnopqrstuvwxyz{|}~\u{b5}\u{3a9}\u{b0}\u{b1}", (30.0, 90.0), 270.0, 0.8),
                ("J2", (3.0, 3.0), 22.5, 1.0),
            ];
            let found = read(&drawn(&texts, layer), layer);
            assert_eq!(found.len(), texts.len(), "{found:#?}");
            for ((text, at, rot, height), w) in texts.iter().zip(&found) {
                assert_eq!(w.text, *text, "{layer:?}");
                assert!(w.exact, "{text}");
                assert!((w.at.0 - at.0).abs() < 0.01 && (w.at.1 - at.1).abs() < 0.01, "{text} is at {:?}, not {at:?}", w.at);
                assert!(crate::search::turn(w.rot, *rot).abs() < 0.05, "{text} is turned by {}, not {rot}", w.rot);
                assert!((w.height - height).abs() < 0.01, "{text}: {}", w.height);
            }
        }
    }

    #[test]
    fn drawings_are_no_letters() {
        // Outlines of parts: a frame, a frame with a notch, corners, a circle of
        // lines, a cross.
        let ring: Vec<Point> =
            (0..=16).map(|k| (30.0 + (f64::from(k) * 22.5).to_radians().cos(), 0.0 + (f64::from(k) * 22.5).to_radians().sin())).collect();
        let lines: [&[Point]; 6] = [
            &[(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
            &[(10.0, 0.0), (14.0, 0.0), (14.0, 6.0), (12.5, 6.0), (12.0, 5.5), (11.5, 6.0), (10.0, 6.0), (10.0, 0.0)],
            &[(20.0, 0.5), (20.0, 0.0), (20.5, 0.0)],
            &[(24.0, 0.5), (24.0, 0.0), (23.5, 0.0)],
            &ring,
            &[(35.0, 0.0), (37.0, 0.0)],
        ];
        let mut file = String::from("%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.12*%\nD10*\n");
        for l in lines {
            for (i, p) in l.iter().enumerate() {
                let _ = writeln!(file, "X{}Y{}D0{}*", (p.0 * 1e6).round(), (p.1 * 1e6).round(), if i == 0 { 2 } else { 1 });
            }
        }
        let found = read(&crate::gerber::read(&(file + "M02*\n")), Layer::Top);
        assert_eq!(found, Vec::new());
    }

    #[test]
    fn designators() {
        let read = |text: &str| designator(&read(&drawn(&[(text, (0.0, 0.0), 0.0, 1.0)], Layer::Top), Layer::Top).remove(0));
        for text in ["R1", "C105", "SW3", "S5", "J2", "Q10", "LED4", "DS1", "I0B8"] {
            let expected = (!text.starts_with("I0")).then_some(text);
            assert_eq!(read(text).as_deref(), expected, "{text}");
        }
        for text in ["GND", "3V3", "V1.0", "R0", "R 1", "2024"] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
