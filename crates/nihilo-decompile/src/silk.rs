//! Reads what is written on the silkscreen, as far as its letters are drawn with a
//! pen.
//!
//! Most programs draw a text letter by letter and in one go, so that strokes next to each
//! other in the file belong together. Eagle sorts the strokes, and only their places tell
//! what belongs together. Letters are compared with those that Nihilo prints: these are
//! read without a doubt, others only if they look much alike.

use crate::gerber::{Form, Image};
use crate::nets::Joined;
use nihilo_geom::{Grid, Point, Rect, font, point_segment, segments};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{DesignRules, Face, sin_cos_deg};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// A line of text.
#[derive(Clone, Debug, PartialEq)]
pub struct Writing {
    pub text: String,
    /// Its middle, and its angle as the language counts it.
    pub at: Point,
    pub rot: f64,
    /// Of a capital letter.
    pub height: f64,
    pub layer: Face,
    /// Every stroke is where our own letters have it.
    pub exact: bool,
    /// What each character may be instead, the likely one first.
    pub readings: Vec<Vec<char>>,
}

type Line = (Point, Point);

/// Strokes that touch each other: a letter, or a part of one.
struct Piece<'f> {
    lines: Vec<Line>,
    width: f64,
    /// Designator of the part that the file says it belongs to.
    part: Option<&'f str>,
}

/// Strokes side by side in one letter, or in one row, with the pieces they come from.
struct Cell {
    lines: Vec<Line>,
    bounds: Rect,
    pieces: Vec<usize>,
}

/// Letters are not larger than this, in millimetres.
const MAX_SIZE: f64 = 8.0;
/// No letter has more strokes.
const STROKES: usize = 200;
/// All strokes of a letter in a row, in heights of a capital: `@` has seven.
const LONGEST: f64 = 15.0;
/// Largest distance between two letters of a text, in heights of its letters.
const SPACE: f64 = 1.6;
/// A stroke that misses its place by so much of the letter's height is another one.
const EXACT: f64 = 0.02;
/// How much a letter of another program may differ: the mean distance of its
/// strokes and a part of the largest, in heights of a capital.
const LOOSE: f64 = 0.14;
/// A reading that differs by so much more than the best one is out of the question.
const AS_GOOD: f64 = 0.04;
/// Next to a text there is more room than between its letters.
const ROOM: f64 = 0.6;
/// Without the help of their order, strokes have to be so much alike on average.
const ALIKE: f64 = 0.1;
/// Pens of letters, as part of their height. A thinner one draws outlines.
const PENS: std::ops::Range<f64> = 0.06..0.35;

/// How others draw letters that ours are not like. As in [`font`]: lines through
/// points of a grid, two digits a point, the baseline at 2, small letters up to 6,
/// capitals up to 8.
const OTHERS: [(char, &str); 22] = [
    ('0', "12 32 43 47 38 18 07 03 12"),
    ('1', "17 28 22"),
    ('3', "08 48 25 35 44 43 32 12 03"),
    ('4', "18 04 44, 36 32"),
    ('A', "02 28 42, 13 33"),
    ('I', "12 18"),
    ('M', "02 08 23 48 42"),
    ('Q', "12 32 43 47 38 18 07 03 12, 33 51"),
    ('a', "16 36 45 42, 44 14 03 12 32 43"),
    ('y', "06 22, 46 10 00"),
    // Those of Eagle.
    ('1', "06 28 22, 02 42"),
    ('D', "02 32 43 47 38 08 02"),
    ('M', "02 08 26 48 42"),
    ('V', "08 04 22 44 48"),
    ('W', "08 02 24 42 48"),
    ('f', "28 17 12, 05 25"),
    ('i', "06 16 12, 02 22, 18 19"),
    ('j', "26 21 10 00, 28 29"),
    ('l', "08 18 12, 02 22"),
    ('t', "17 13 22, 06 26"),
    ('w', "06 03 12 23 32 43 46"),
    ('y', "06 03 12 42, 46 41 30 20"),
];

pub fn read(image: &Image, layer: Face) -> Vec<Writing> {
    static LETTERS: OnceLock<Letters> = OnceLock::new();
    let letters = LETTERS.get_or_init(Letters::new);
    let pieces = pieces(image);
    let runs = || pieces.chunk_by(|a, b| a.width == b.width && a.part == b.part && near(a, b));
    let mut found: Vec<Read> = runs().flat_map(|run| letters.in_turn(run, layer)).collect();
    if is_ours(image) {
        let longest = found.iter().filter(|r| r.writing.exact).max_by_key(|r| r.writing.readings.len());
        let height = longest.map_or(DesignRules::default().silk_text_mm, |r| r.writing.height);
        let texts = |run: &[Piece]| match run[0].part {
            Some(_) => letters.in_turn(run, layer),
            None => letters.in_any(run, layer, Order::Ours(height)),
        };
        found = runs().flat_map(texts).collect();
    } else if found.is_empty() || !found.iter().all(|r| r.writing.exact) {
        let sorted: Vec<Read> = by_width(whole(&pieces)).iter().flat_map(|p| letters.in_any(p, layer, Order::Sorted)).collect();
        // Letters that belong together make long texts, others only make short ones.
        let told = |of: &[Read]| of.iter().filter(|r| r.is_sure()).map(|r| (r.writing.readings.len() - 1) * r.weight()).sum::<usize>();
        if 10 * told(&sorted) > 11 * told(&found) {
            found = sorted;
        }
    }
    found.into_iter().map(|r| r.writing).collect()
}

/// Whether Nihilo wrote a file.
fn is_ours(image: &Image) -> bool {
    image.attributes.iter().any(|(name, values)| name == "GenerationSoftware" && values.first().is_some_and(|v| v == "Nihilo"))
}

/// What is known about the strokes of a file.
#[derive(Clone, Copy, PartialEq)]
enum Order {
    /// Nihilo drew them: nothing but its own letters, all of one height.
    Ours(f64),
    /// Those of a letter follow each other.
    InTurn,
    Sorted,
}

/// A writing, how much its letters differ from those we know, on average, and the pieces
/// it is made of.
struct Read {
    writing: Writing,
    off: f64,
    pieces: Vec<usize>,
}

impl Read {
    /// Of a letter: exact ones are worth more.
    fn weight(&self) -> usize {
        if self.writing.exact { 3 } else { 2 }
    }

    /// Our own letters, and not strokes of a drawing that are all alike.
    fn is_word(&self) -> bool {
        let mut letters = self.writing.text.chars().filter(|c| c.is_alphanumeric());
        let first = letters.next();
        self.writing.exact && letters.any(|c| Some(c) != first)
    }

    /// In steps that make a difference.
    fn doubt(&self) -> usize {
        (self.off / 0.02) as usize
    }

    fn upright(&self) -> bool {
        (self.writing.rot + 89.0).rem_euclid(360.0) < 180.0
    }

    /// Whether letters can be trusted that were only put together by their places. Few
    /// people write upside down, but many letters are others then.
    fn is_sure(&self) -> bool {
        let text = &self.writing.text;
        let letters = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).count();
        let words = letters(text) > 3 || text.split(' ').any(|w| letters(w) > 1);
        // Lines and circles of a drawing.
        let marks = text.contains(['|', '°', 'Ω', '~', '^', '`']);
        let alike = if self.upright() { ALIKE } else { ALIKE / 2.0 };
        self.writing.exact || self.off < alike && words && !marks && 2 * letters(text) > self.writing.readings.len()
    }
}

/// The first of the best.
trait FirstMax: Iterator + Sized {
    fn first_max<K: Ord>(self, key: impl Fn(&Self::Item) -> K) -> Option<Self::Item> {
        self.fold(None, |best: Option<Self::Item>, x| match &best {
            Some(b) if key(b) >= key(&x) => best,
            _ => Some(x),
        })
    }
}
impl<I: Iterator> FirstMax for I {}

/// Around both.
fn around(a: Rect, b: Rect) -> Rect {
    Rect { min: (a.min.0.min(b.min.0), a.min.1.min(b.min.1)), max: (a.max.0.max(b.max.0), a.max.1.max(b.max.1)) }
}

fn bounds(lines: &[Line]) -> Rect {
    Rect::around(lines.iter().flat_map(|l| [l.0, l.1])).expect("a piece has strokes")
}

fn pieces(image: &Image) -> Vec<Piece<'_>> {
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
        let part = image.label(o).part.as_deref();
        let points = crate::geometry::points(edge);
        for w in points.windows(2) {
            let line = (w[0], w[1]);
            let meets = |l: &Line| segments(l.0, l.1, line.0, line.1) < 0.3 * width;
            let touches = |p: &Piece| p.width == *width && p.part == part && p.lines.iter().rev().take(STROKES).any(meets);
            match out.last_mut().filter(|p| open && touches(p)) {
                Some(p) => p.lines.push(line),
                None => out.push(Piece { lines: vec![line], width: *width, part }),
            }
            open = true;
        }
    }
    // Outlines of parts and frames; a run ends where one of them stood.
    out
}

/// Puts pieces together that touch, wherever they stand in the file.
fn whole<'f>(pieces: &[Piece<'f>]) -> Vec<Piece<'f>> {
    let mut grid = Grid::new(0.5);
    let mut before: Vec<usize> = Vec::new();
    let mut joined = Joined::new(pieces.len());
    for (i, p) in pieces.iter().enumerate().filter(|(_, p)| small(p) && p.lines.len() <= STROKES) {
        let (place, reach) = (bounds(&p.lines), 0.3 * p.width);
        for j in grid.near(&place.grown(reach)).into_iter().map(|n| before[n]) {
            let q = &pieces[j];
            let meets = || p.lines.iter().any(|a| q.lines.iter().any(|b| segments(a.0, a.1, b.0, b.1) < reach));
            if q.width == p.width && joined.root(i) != joined.root(j) && meets() {
                joined.join(i, j);
            }
        }
        grid.insert(place);
        before.push(i);
    }
    let mut out: BTreeMap<usize, Piece> = BTreeMap::new();
    for (i, p) in pieces.iter().enumerate() {
        out.entry(joined.root(i)).or_insert(Piece { lines: Vec::new(), ..*p }).lines.extend(&p.lines);
    }
    out.into_values().collect()
}

/// What can be letters, those of one pen together.
fn by_width(mut pieces: Vec<Piece<'_>>) -> Vec<Vec<Piece<'_>>> {
    pieces.retain(|p| small(p) && p.lines.len() <= STROKES);
    pieces.sort_by(|a, b| a.width.total_cmp(&b.width));
    let mut out: Vec<Vec<Piece>> = Vec::new();
    for p in pieces {
        match out.last_mut().filter(|l| l[0].width == p.width) {
            Some(l) => l.push(p),
            None => out.push(vec![p]),
        }
    }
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
    dx.hypot_(dy) < 1.8 * size(p).max(size(q)).max(6.0 * a.width)
}

/// Directions that a text may have: letters stand on lines, so it is one that most
/// strokes have, or across, or the other way.
fn angles(run: &[Piece]) -> Vec<f64> {
    let mut found: Vec<(f64, f64)> = Vec::new();
    for (a, b) in run.iter().flat_map(|p| &p.lines) {
        let length = (b.0 - a.0).hypot_(b.1 - a.1);
        let angle = (b.1 - a.1).atan2_(b.0 - a.0).to_degrees().rem_euclid(90.0);
        let off = |x: f64| ((x - angle + 45.0).rem_euclid(90.0) - 45.0).abs();
        match found.iter_mut().find(|f| off(f.0) < 0.3) {
            Some(f) => f.1 += length,
            None => found.push((angle, length)),
        }
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    let whole = |a: f64| if (a - a.round()).abs() < 0.05 { a.round() } else { (a * 100.0).round() / 100.0 };
    let quarters = |f: (f64, f64)| [0.0, 90.0, 180.0, 270.0].map(|q| (whole(f.0) + q).rem_euclid(360.0));
    found.into_iter().take(3).flat_map(quarters).collect()
}

/// One thing that a drawing of a letter may be.
struct Reading {
    letter: char,
    /// How much it differs, as [`LOOSE`] counts.
    off: f64,
    exact: bool,
}

/// Everything that can be printed, one capital letter high, from the left edge of
/// its strokes on.
struct Letters {
    glyphs: Vec<Glyph>,
}

struct Glyph {
    letter: char,
    lines: Vec<Line>,
    /// Of all strokes together.
    length: f64,
    bounds: Rect,
    samples: Vec<Point>,
    /// For the cells of [`FIELD`]: every point of a cell is at least so far from the
    /// strokes. Most letters are told apart by this alone.
    field: Vec<f64>,
}

/// The area around a letter that is divided into cells, from corner to corner, and
/// their size.
const FIELD: Rect = Rect { min: (-0.12, -0.52), max: (0.8, 1.52) };
const CELL: f64 = 0.04;

/// Columns and rows of cells.
fn cells() -> (usize, usize) {
    (((FIELD.max.0 - FIELD.min.0) / CELL).round() as usize, ((FIELD.max.1 - FIELD.min.1) / CELL).round() as usize)
}

impl Glyph {
    fn ours(letter: char) -> Glyph {
        Glyph::new(letter, &font::strokes(&letter.to_string()))
    }

    fn other(&(letter, drawing): &(char, &str)) -> Glyph {
        let digit = |b: u8| f64::from(b - b'0');
        let point = |p: &str| (digit(p.as_bytes()[0]) / 6.0, (digit(p.as_bytes()[1]) - 2.0) / 6.0 - 0.5);
        Glyph::new(letter, &drawing.split(", ").map(|l| l.split(' ').map(point).collect()).collect::<Vec<_>>())
    }

    fn new(letter: char, strokes: &[Vec<Point>]) -> Glyph {
        let lines: Vec<Line> = strokes.iter().flat_map(|l| l.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()).collect();
        let left = bounds(&lines).min.0;
        let lines: Vec<Line> = lines.iter().map(|(a, b)| ((a.0 - left, a.1 + 0.5), (b.0 - left, b.1 + 0.5))).collect();
        let (columns, rows) = cells();
        let middle = |k: usize, from: f64| from + (k as f64 + 0.5) * CELL;
        let cell = |k: usize| to_lines((middle(k % columns, FIELD.min.0), middle(k / columns, FIELD.min.1)), &lines);
        let field = (0..columns * rows).map(|k| (cell(k) - CELL * std::f64::consts::FRAC_1_SQRT_2).max(0.0)).collect();
        Glyph { letter, bounds: bounds(&lines), length: length(&lines), samples: samples(&lines), field, lines }
    }

    /// No point of the letter is nearer to it than this.
    fn at_least(&self, p: Point) -> f64 {
        let index = |v: f64, from: f64, count: usize| ((v - from) / CELL).clamp(0.0, count as f64 - 1.0) as usize;
        let (columns, rows) = cells();
        let outside = |v: f64, lo: f64, hi: f64| (lo - v).max(v - hi).max(0.0);
        let far = outside(p.0, FIELD.min.0, FIELD.max.0).max(outside(p.1, FIELD.min.1, FIELD.max.1));
        if far > 0.0 { far } else { self.field[index(p.1, FIELD.min.1, rows) * columns + index(p.0, FIELD.min.0, columns)] }
    }

    /// How far a drawing is from this letter, on average and at most, if that is less
    /// than the limit that `within` sets. The drawing is given by its strokes and by
    /// points on them, and made wider by a factor.
    fn unlike(&self, own: &[Line], points: &[Point], wider: f64, within: impl Fn(f64, f64) -> bool) -> Option<(f64, f64)> {
        let fitted = |p: &Point| (p.0 * wider, p.1);
        let (mut mean, mut most) = (0.0, 0.0f64);
        for p in points {
            let far = self.at_least(fitted(p));
            (mean, most) = (mean + far / points.len() as f64, most.max(far));
            if !within(mean, most) {
                return None;
            }
        }
        let own: Vec<Line> = own.iter().map(|(a, b)| (fitted(a), fitted(b))).collect();
        let there = spread(points.iter().map(|p| to_lines(fitted(p), &self.lines)));
        let back = spread(self.samples.iter().map(|p| to_lines(*p, &own)));
        let both = (there.0.max(back.0), there.1.max(back.1));
        within(both.0, both.1).then_some(both)
    }
}

fn length(lines: &[Line]) -> f64 {
    lines.iter().map(|(a, b)| (b.0 - a.0).hypot_(b.1 - a.1)).sum()
}

/// Distance from a point to the nearest of some strokes.
fn to_lines(p: Point, lines: &[Line]) -> f64 {
    lines.iter().map(|l| point_segment(p, l.0, l.1)).fold(f64::INFINITY, f64::min)
}

/// Points along strokes, in even steps.
fn samples(lines: &[Line]) -> Vec<Point> {
    let mut out = Vec::new();
    for (p, q) in lines {
        let steps = ((q.0 - p.0).hypot_(q.1 - p.1) / 0.08).ceil().max(1.0) as usize;
        out.extend((0..=steps).map(|k| k as f64 / steps as f64).map(|t| (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1))));
    }
    out
}

/// Mean and largest of some distances.
fn spread(distances: impl Iterator<Item = f64>) -> (f64, f64) {
    let (sum, most, count) = distances.fold((0.0, 0.0f64, 0.0), |(s, m, n), d| (s + d, m.max(d), n + 1.0));
    (sum / f64::max(count, 1.0), most)
}

/// Height and base line that a line of text has if its strokes reach so far: from
/// and to in heights of a capital.
const EXTENTS: [(f64, f64); 8] = [
    (0.0, 1.0),
    (0.0, 2.0 / 3.0),
    (-1.0 / 3.0, 2.0 / 3.0),
    (-1.0 / 3.0, 1.0),
    (-1.0 / 6.0, 1.0),
    (-1.0 / 6.0, 7.0 / 6.0),
    (0.0, 7.0 / 6.0),
    (-1.0 / 3.0, 7.0 / 6.0),
];

/// Heights that letters may have which reach so far together, and where they stand.
fn heights(all: Rect, order: Order) -> Vec<(f64, f64)> {
    match order {
        // The lowest stroke may begin at any step of the grid.
        Order::Ours(height) => (0..=6).map(|k| (height, all.min.1 - (f64::from(k) - 2.0) / 6.0 * height)).collect(),
        _ => EXTENTS.map(|(low, high)| tall(all) / (high - low)).into_iter().zip(EXTENTS).map(|(h, e)| (h, all.min.1 - e.0 * h)).collect(),
    }
}

fn tall(r: Rect) -> f64 {
    r.max.1 - r.min.1
}

/// Letters that stand side by side.
struct Row {
    cells: Vec<Cell>,
    all: Rect,
    tallest: f64,
}

impl Row {
    fn new(cell: Cell) -> Row {
        Row { all: cell.bounds, tallest: tall(cell.bounds), cells: vec![cell] }
    }

    fn last(&self) -> Rect {
        self.cells.last().expect("a row has letters").bounds
    }

    /// Takes strokes that belong to the last letter or are the next one; others it gives
    /// back. Letters are as high as `least` at least, and some as `tallest`.
    fn take(&mut self, cell: Cell, least: f64, tallest: f64) -> Option<Cell> {
        let (line, last, own) = (self.all, self.last(), cell.bounds);
        let height = tall(line).max(tall(own)).max(least);
        let tallest = tallest.max(self.tallest).max(tall(own));
        // From the foot of a `y` to the top of a bracket is less than two capitals.
        let same_line =
            own.min.1 < line.max.1 + 0.4 * height && own.max.1 > line.min.1 - 0.4 * height && tall(around(line, own)) < 1.7 * tallest;
        let shared = last.max.0.min(own.max.0) - last.min.0.max(own.min.0);
        let narrow = (last.max.0 - last.min.0).min(own.max.0 - own.min.0);
        // The bars of an H only meet the line between them.
        if same_line && shared > 0.5 * narrow - 0.02 * height {
            let letter = self.cells.last_mut().expect("a row has letters");
            letter.lines.extend(cell.lines);
            letter.pieces.extend(cell.pieces);
            letter.bounds = around(last, own);
        } else if same_line && own.min.0 > last.max.0 && own.min.0 - last.max.0 < SPACE * height {
            self.cells.push(cell);
        } else {
            return Some(cell);
        }
        self.all = around(line, own);
        self.tallest = self.tallest.max(tall(self.last()));
        None
    }
}

/// Pieces as rows of letters. Those that the file has in turn only go on with the last
/// row, the others with any.
fn rows(mut cells: Vec<Cell>, order: Order) -> Vec<Row> {
    let in_turn = order != Order::Sorted;
    let (least, tallest) = match order {
        Order::Ours(height) => (height, height),
        Order::InTurn => (0.0, cells.iter().map(|c| tall(c.bounds)).fold(0.0, f64::max)),
        Order::Sorted => (0.0, 0.0),
    };
    if !in_turn {
        cells.sort_by(|a, b| a.bounds.min.0.total_cmp(&b.bounds.min.0));
    }
    let mut rows: Vec<Row> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for cell in cells {
        let left = cell.bounds.min.0;
        let mut rest = Some(cell);
        for r in open.iter().rev() {
            let Some(cell) = rest else { break };
            rest = rows[*r].take(cell, least, tallest);
        }
        let Some(cell) = rest else { continue };
        open.retain(|r| !in_turn && left - rows[*r].last().max.0 < SPACE * MAX_SIZE);
        open.push(rows.len());
        rows.push(Row::new(cell));
    }
    rows
}

impl Letters {
    fn new() -> Letters {
        let ours = ('!'..='~').chain(['µ', 'Ω', '°', '±']).map(Glyph::ours);
        Letters { glyphs: ours.chain(OTHERS.iter().map(Glyph::other)).collect() }
    }

    /// Reads pieces that follow each other in the file: in the direction that says most,
    /// and texts in our letters that stand in another one.
    fn in_turn(&self, run: &[Piece], layer: Face) -> Vec<Read> {
        let read: Vec<Vec<Read>> = angles(run).into_iter().map(|rot| self.lines(run, rot, layer, Order::InTurn)).collect();
        // More letters are better, exact ones best, then what is most alike, then what
        // stands upright.
        let worth = |w: &Vec<Read>| {
            let count = w.iter().map(|r| r.writing.readings.len() * r.weight()).sum::<usize>();
            (count, Reverse(w.iter().map(Read::doubt).max()), w.iter().filter(|r| r.upright()).count())
        };
        let Some(best) = (0..read.len()).first_max(|i| worth(&read[*i])) else { return Vec::new() };
        let (mut found, mut others) = (Vec::new(), Vec::new());
        for (i, reads) in read.into_iter().enumerate() {
            if i == best { found = reads } else { others.extend(reads.into_iter().filter(Read::is_word)) }
        }
        others.sort_by_key(|r| Reverse((r.writing.readings.len(), r.upright())));
        for r in others {
            let meets = |f: &Read| f.pieces.iter().any(|i| r.pieces.contains(i));
            if !found.iter().any(|f| f.writing.exact && meets(f)) {
                found.retain(|f| !meets(f));
                found.push(r);
            }
        }
        if found.is_empty() {
            return found;
        }
        // What stood in the way of a text is read now.
        let mut used = vec![false; run.len()];
        found.iter().flat_map(|r| &r.pieces).for_each(|i| used[*i] = true);
        let mut from = 0;
        for part in used.chunk_by(|a, b| a == b) {
            if !part[0] {
                for mut r in self.in_turn(&run[from..from + part.len()], layer).into_iter().filter(Read::is_word) {
                    r.pieces.iter_mut().for_each(|i| *i += from);
                    found.push(r);
                }
            }
            from += part.len();
        }
        found.sort_by_key(|r| r.pieces.iter().min().copied());
        found
    }

    /// Reads pieces that may be texts in many directions: the best one first, then the
    /// best of what is left.
    fn in_any(&self, pieces: &[Piece], layer: Face, order: Order) -> Vec<Read> {
        let mut found: Vec<Read> = angles(pieces).into_iter().flat_map(|rot| self.lines(pieces, rot, layer, order)).collect();
        let doubt = |r: &Read| ((r.off + if r.upright() { 0.0 } else { 0.03 }) / 0.01) as usize;
        found.sort_by_key(|r| (Reverse(r.writing.readings.len() * r.weight()), doubt(r)));
        let mut used = vec![false; pieces.len()];
        found.retain(|r| {
            let free = !r.pieces.iter().any(|i| used[*i]);
            if free {
                r.pieces.iter().for_each(|i| used[*i] = true);
            }
            free
        });
        found.sort_by_key(|r| r.pieces.iter().min().copied());
        found
    }

    /// Reads pieces as text that is turned by `rot`.
    fn lines(&self, pieces: &[Piece], rot: f64, layer: Face, order: Order) -> Vec<Read> {
        let in_turn = order != Order::Sorted;
        let (s, c) = sin_cos_deg(-rot);
        let mirror = if layer == Face::Bottom { -1.0 } else { 1.0 };
        let level = |p: Point| (mirror * (c * p.0 - s * p.1), s * p.0 + c * p.1);
        let board = |p: Point| {
            let (s, c) = sin_cos_deg(rot);
            let p = (mirror * p.0, p.1);
            (c * p.0 - s * p.1, s * p.0 + c * p.1)
        };
        let cell = |(i, p): (usize, &Piece)| {
            let lines: Vec<Line> = p.lines.iter().map(|(a, b)| (level(*a), level(*b))).collect();
            Cell { bounds: bounds(&lines), lines, pieces: vec![i] }
        };
        let rows = rows(pieces.iter().enumerate().map(cell).collect(), order);
        let mut out = Vec::new();
        // Parts of rows, and the room beside them where they were parted.
        let mut open: Vec<(&[Cell], f64)> = rows.iter().map(|r| (r.cells.as_slice(), f64::INFINITY)).rev().collect();
        while let Some((cells, room)) = open.pop() {
            // A letter by itself among other strokes is a part of a drawing.
            if cells.len() == 1 && rows.len() > 1 && !matches!(order, Order::Ours(_)) {
                continue;
            }
            let read = self.text(cells, pieces[0].width, order).map(|mut r| {
                (r.writing.at, r.writing.rot, r.writing.layer) = (board(r.writing.at), rot, layer);
                r
            });
            let Some(mut read) = read.filter(|r| in_turn || r.is_sure()) else {
                // A drawing may stand beside a text, or one that is turned.
                if order != Order::InTurn
                    && let Some((i, gap)) = widest_gap(cells)
                {
                    open.extend([(&cells[i..], gap.min(room)), (&cells[..i], gap.min(room))]);
                }
                continue;
            };
            if order == Order::InTurn
                && !read.writing.exact
                && let Some(words) = self.words(cells, pieces[0].width)
            {
                open.extend(words.into_iter().rev().map(|w| (w, room)));
                continue;
            }
            let seam = seam(cells, &read.writing);
            if let Some(i) = seam.filter(|_| in_turn) {
                open.extend([(&cells[i..], room), (&cells[..i], room)]);
            } else if in_turn || room > ROOM * read.writing.height {
                // Our letters, but not our spaces.
                read.writing.exact &= seam.is_none();
                out.push(read);
            }
        }
        out
    }

    /// The words in our letters that a line falls into, if nothing is left over. Those of
    /// neighbours may be a little higher or lower.
    fn words<'c>(&self, mut cells: &'c [Cell], width: f64) -> Option<Vec<&'c [Cell]>> {
        let is_word = |cells: &[Cell]| self.text(cells, width, Order::InTurn).is_some_and(|r| r.is_word());
        let mut words = Vec::new();
        while !cells.is_empty() {
            let count = (2..=cells.len()).take_while(|n| is_word(&cells[..*n])).last()?;
            let (word, rest) = cells.split_at(count);
            words.push(word);
            cells = rest;
        }
        Some(words)
    }

    /// Reads letters that stand upright side by side.
    fn text(&self, cells: &[Cell], width: f64, order: Order) -> Option<Read> {
        let all = cells.iter().map(|c| c.bounds).reduce(around)?;
        let ours = matches!(order, Order::Ours(_));
        let mut best: Option<(f64, f64, f64, Vec<Vec<Reading>>)> = None;
        for (height, base) in heights(all, order) {
            if !(0.4..=MAX_SIZE).contains(&height) {
                continue;
            }
            let loose = !ours && PENS.contains(&(width / height));
            let read: Option<Vec<_>> = cells.iter().map(|c| self.letter(&c.lines, base, height, loose)).collect();
            let Some(read) = read else { continue };
            let off = read.iter().map(|r| r[0].off).sum::<f64>() / cells.len() as f64;
            // The likely heights come first; another has to be clearly better.
            if best.as_ref().is_none_or(|b| off < b.0 - 0.015) {
                best = Some((off, height, base, read));
            }
        }
        let (off, height, base, mut read) = best?;
        let exact = read.iter().all(|r| r[0].exact);
        if !exact {
            choose_zeros(&mut read);
        }
        // One stroke, or one letter that nearly fits, may be any drawing.
        let strokes: usize = cells.iter().map(|c| c.lines.len()).sum();
        let sign = cells.len() == 1 && !(exact && read[0][0].letter.is_alphanumeric());
        if !ours && (strokes < 3 || sign) {
            return None;
        }
        let mut text = String::new();
        for (i, r) in read.iter().enumerate() {
            let gap = if i > 0 { (cells[i].bounds.min.0 - cells[i - 1].bounds.max.0) / height } else { 0.0 };
            // The only letter that has its strokes side by side.
            if r[0].letter == '\'' && text.ends_with('\'') && gap < 0.45 {
                text.pop();
                text.push('"');
                continue;
            }
            if gap > if exact { 0.75 } else { 0.6 } {
                text.push(' ');
            }
            text.push(r[0].letter);
        }
        let middle = if exact {
            // Where the first letter has to be tells where the text has its middle.
            let left = Rect::around(font::strokes(&text).into_iter().flatten()).map_or(0.0, |r| r.min.0);
            (all.min.0 - left * height, base + 0.5 * height)
        } else {
            ((all.min.0 + all.max.0) / 2.0, base + 0.5 * height)
        };
        let readings = read.into_iter().map(|r| r.into_iter().map(|x| x.letter).collect()).collect();
        let pieces = cells.iter().flat_map(|c| c.pieces.iter().copied()).collect();
        Some(Read { writing: Writing { text, at: middle, rot: 0.0, height, layer: Face::Top, exact, readings }, off, pieces })
    }

    /// What a letter may be, the likeliest first. Not `loose`: only our own letters.
    fn letter(&self, lines: &[Line], base: f64, height: f64, loose: bool) -> Option<Vec<Reading>> {
        let left = bounds(lines).min.0;
        let scaled = |p: Point| ((p.0 - left) / height, (p.1 - base) / height);
        let own: Vec<Line> = lines.iter().map(|(a, b)| (scaled(*a), scaled(*b))).collect();
        let (size, drawn) = (bounds(&own), length(&own));
        if drawn > LONGEST {
            return None;
        }
        let points = samples(&own);
        let mut found: Vec<Reading> = Vec::new();
        for (k, g) in self.glyphs.iter().enumerate() {
            let ours = k + OTHERS.len() < self.glyphs.len();
            let b = &g.bounds;
            if (b.min.1 - size.min.1).abs() > 0.2 || (b.max.1 - size.max.1).abs() > 0.2 {
                continue;
            }
            if ours && let Some((_, most)) = g.unlike(&own, &points, 1.0, |_, most| most < EXACT) {
                found.push(Reading { letter: g.letter, off: most, exact: true });
                continue;
            }
            // The same letter needs as much ink, even if some strokes are drawn twice and
            // a dot is a small square.
            if !loose || !(0.5..2.2).contains(&((drawn + 0.6) / (g.length + 0.6))) {
                continue;
            }
            // Others draw the same letters wider or narrower.
            let (w, want) = (size.max.0, b.max.0);
            let wider = if w > 0.1 && want > 0.1 && (0.55..1.8).contains(&(want / w)) { want / w } else { 1.0 };
            let off = |mean: f64, most: f64| mean + 0.3 * most;
            if let Some((mean, most)) = g.unlike(&own, &points, wider, |mean, most| off(mean, most) < LOOSE) {
                found.push(Reading { letter: g.letter, off: EXACT + off(mean, most), exact: false });
            }
        }
        found.sort_by(|a, b| a.off.total_cmp(&b.off));
        let best = found.first()?.off;
        found.retain(|f| f.off < best + AS_GOOD);
        Some(found)
    }
}

/// Where a text in our letters ends and another one begins that only stands beside it:
/// their distance is not that of letters or words.
fn seam(cells: &[Cell], w: &Writing) -> Option<usize> {
    let width = |text: &str| Rect::around(font::strokes(text).into_iter().flatten()).map_or(0.0, |r| r.max.0 - r.min.0);
    // Every letter with the space before it.
    let mut letters: Vec<String> = Vec::new();
    for c in w.text.chars() {
        match letters.last_mut() {
            Some(l) if l == " " => l.push(c),
            _ => letters.push(c.into()),
        }
    }
    if !w.exact || letters.len() != cells.len() {
        return None;
    }
    (1..cells.len()).find(|i| {
        let own = cells[*i].bounds.max.0 - cells[i - 1].bounds.min.0;
        let pair = format!("{}{}", letters[i - 1].trim(), letters[*i]);
        (own / w.height - width(&pair)).abs() > 0.03
    })
}

/// The letter before which most room is, and how much.
fn widest_gap(cells: &[Cell]) -> Option<(usize, f64)> {
    let gap = |i: usize| (i, cells[i].bounds.min.0 - cells[i - 1].bounds.max.0);
    (1..cells.len()).map(gap).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Most letters for the silkscreen have the same drawing for O and 0. Next to a digit
/// it is a 0.
fn choose_zeros(read: &mut [Vec<Reading>]) {
    let round = |r: &[Reading]| {
        let has = |c| r.iter().any(|x| x.letter == c);
        matches!(r[0].letter, 'O' | '0') && has('O') && has('0')
    };
    let digit = |r: Option<&Vec<Reading>>| r.is_some_and(|r| r[0].letter.is_ascii_digit());
    for i in 0..read.len() {
        if !round(&read[i]) {
            continue;
        }
        let before = read[..i].iter().rev().find(|r| !round(r));
        let after = read[i..].iter().find(|r| !round(r));
        let wanted = if digit(before) || digit(after) { '0' } else { 'O' };
        read[i].sort_by_key(|x| x.letter != wanted);
    }
}

/// Whether a writing may say a text: in many hands `O` and `0` are the same, or `S` and
/// `5`.
pub fn may_say(w: &Writing, text: &str) -> bool {
    let letters = || text.chars().filter(|c| *c != ' ');
    w.readings.len() == letters().count() && w.readings.iter().zip(letters()).all(|(r, c)| r.contains(&c))
}

/// A designator, if a writing can be one: letters are read as letters and digits as
/// digits. `51` in a strange hand may be `S1`; in our own it is a number.
pub fn designator(w: &Writing) -> Option<String> {
    let count = w.readings.len();
    if w.text.contains(' ') || w.text.chars().count() != count {
        return None;
    }
    // Up to three letters, up to four digits. How many characters are then not what
    // they look like most:
    let read = |letters: usize| -> Option<(usize, String)> {
        let digits = count.checked_sub(letters).filter(|d| (1..=4).contains(d))?;
        let mut other = 0;
        let mut text = String::new();
        for (i, r) in w.readings.iter().enumerate() {
            let fits = |c: &char| if i < count - digits { c.is_ascii_uppercase() } else { c.is_ascii_digit() };
            let at = r.iter().position(fits)?;
            other += usize::from(at > 0);
            text.push(r[at]);
        }
        (!text[letters..].starts_with('0')).then_some((other, text))
    };
    let (other, text) = (1..=3).filter_map(read).min_by_key(|r| r.0)?;
    (other == 0 || !w.exact).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    const HEADER: &str = "%TF.GenerationSoftware,Nihilo,nihilo-fab,0.1.0*%\n";

    /// The strokes of texts: text, middle, angle, height.
    fn strokes(texts: &[(&str, Point, f64, f64)], layer: Face) -> Vec<Line> {
        let mut out = Vec::new();
        for (text, at, rot, height) in texts {
            let place = |p: Point| crate::search::placed(*at, *rot, layer, (p.0 * height, p.1 * height));
            out.extend(font::strokes(text).iter().flat_map(|l| l.windows(2)).map(|w| (place(w[0]), place(w[1]))));
        }
        out
    }

    fn file(strokes: &[Line]) -> String {
        let mut file = String::from("%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.15*%\nD10*\n");
        let place = |p: Point| format!("X{}Y{}", (p.0 * 1e6).round(), (p.1 * 1e6).round());
        for (from, to) in strokes {
            let _ = writeln!(file, "{}D02*\n{}D01*", place(*from), place(*to));
        }
        file + "M02*\n"
    }

    fn image(strokes: &[Line]) -> Image {
        crate::gerber::read(&file(strokes))
    }

    fn drawn(texts: &[(&str, Point, f64, f64)], layer: Face) -> Image {
        image(&strokes(texts, layer))
    }

    #[test]
    fn reads_what_nihilo_prints() {
        for layer in Face::ALL {
            let texts = [
                ("SENTINEL v1.0", (20.0, 10.0), 0.0, 1.0),
                ("5V in (max 500 mA)", (5.0, 30.0), 90.0, 1.0),
                ("GND TX RX 3V3", (40.0, 30.0), 180.0, 1.0),
                ("!\"#$%&'()*+,-./0123456789:;<=>?@", (30.0, 50.0), 0.0, 1.2),
                ("ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`", (30.0, 60.0), 37.0, 1.0),
                ("abcdefghijklmnopqrstuvwxyz{|}~\u{b5}\u{3a9}\u{b0}\u{b1}", (30.0, 90.0), 270.0, 0.8),
                ("J2", (3.0, 3.0), 22.5, 1.0),
            ];
            // In our own files all texts have one height.
            let own = texts.map(|(text, at, rot, _)| (text, at, rot, 1.2));
            let files = [(texts, file(&strokes(&texts, layer))), (own, HEADER.to_string() + &file(&strokes(&own, layer)))];
            for (texts, file) in files {
                let found = read(&crate::gerber::read(&file), layer);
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
    }

    #[test]
    fn signs_by_themselves() {
        let signs = [
            ("+", (10.0, 10.0), 0.0, 1.25),
            ("-", (10.0, 12.54), 0.0, 1.25),
            ("L", (20.0, 10.0), 90.0, 1.25),
            ("1", (21.4, 10.0), 0.0, 1.25),
            ("=", (40.0, 12.0), 90.0, 1.25),
        ];
        let expected = |texts: &[(&'static str, Point, f64, f64)], file: &str| {
            let found = read(&crate::gerber::read(file), Face::Top);
            assert_eq!(found.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), texts.iter().map(|t| t.0).collect::<Vec<_>>());
            for (w, (text, at, rot, height)) in found.iter().zip(texts) {
                assert!(w.exact && (w.at.0 - at.0).hypot_(w.at.1 - at.1) < 0.01 && w.rot == *rot, "{text}: {w:?}");
                assert!((w.height - height).abs() < 0.01, "{text}: {w:?}");
            }
        };
        // Our own files hold nothing but texts and what belongs to a part. Another text
        // tells how high they are.
        let line = [((30.0, 10.0), (30.6, 10.0)), ((30.6, 10.0), (30.6, 10.6))];
        let with_word: Vec<_> = signs.iter().copied().chain([("GND", (30.0, 20.0), 0.0, 1.25)]).collect();
        let own =
            HEADER.to_string() + "%TO.C,D1*%\n" + &file(&line).replace("M02*\n", "%TD.C*%\n") + &file(&strokes(&with_word, Face::Top));
        expected(&with_word, &own);
        // Else they have the usual height.
        let usual = signs.map(|(text, at, rot, _)| (text, at, rot, 1.0));
        expected(&usual, &(HEADER.to_string() + &file(&strokes(&usual, Face::Top))));
        // In the files of others a cross may be anything.
        expected(&[], &file(&strokes(&signs, Face::Top)));
    }

    #[test]
    fn strokes_in_the_order_of_the_pen() {
        for layer in Face::ALL {
            let texts = [
                ("IOREF", (10.0, 10.0), 90.0, 1.0),
                ("RESET", (12.54, 10.0), 90.0, 1.0),
                ("ANALOG IN", (24.0, 10.0), 0.0, 1.5),
                ("C12", (24.2, 12.2), 0.0, 1.5),
                ("R7", (30.5, 12.0), 0.0, 1.0),
            ];
            let mut lines = strokes(&texts, layer);
            // The outline of a part beside a text, drawn with the same pen.
            lines.extend([((32.0, 11.0), (32.0, 13.0)), ((32.8, 11.0), (32.8, 13.0))]);
            // From one end of the board to the other, whatever a stroke is a part of.
            lines.sort_by(|a, b| (a.0.0 + 0.1 * a.0.1).total_cmp(&(b.0.0 + 0.1 * b.0.1)));
            let mut found = read(&image(&lines), layer);
            found.sort_by(|a, b| a.at.0.total_cmp(&b.at.0));
            let names: Vec<&str> = found.iter().map(|w| w.text.as_str()).collect();
            assert_eq!(names, ["IOREF", "RESET", "ANALOG IN", "C12", "R7"], "{layer:?}");
            for (w, (text, at, rot, _)) in found.iter().zip(&texts) {
                assert!(
                    w.exact && (w.at.0 - at.0).hypot_(w.at.1 - at.1) < 0.01 && crate::search::turn(w.rot, *rot).abs() < 0.05,
                    "{text}: {w:?}"
                );
            }
        }
    }

    #[test]
    fn texts_side_by_side() {
        let width = |text: &str| Rect::around(font::strokes(text).into_iter().flatten()).map_or(0.0, |r| r.max.0 - r.min.0);
        // Not just the distances that letters and words have.
        for gap in [0.1, 0.5, 0.65, 1.2] {
            let next = 10.0 + width("R4") / 2.0 + gap + width("R 5") / 2.0;
            let file = drawn(&[("R4", (10.0, 10.0), 90.0, 1.0), ("R 5", (10.0, next), 90.0, 1.0)], Face::Top);
            let found: Vec<String> = read(&file, Face::Top).into_iter().map(|w| w.text).collect();
            assert_eq!(found, ["R4", "R 5"], "{gap} mm");
        }
    }

    #[test]
    fn designators_of_neighbours() {
        // From the side the 1 of the first is a dash in front of the second.
        let texts = [("Q1", (39.18, 36.75), 0.0, 1.0), ("R3", (40.0, 38.54), 90.0, 1.0), ("U3", (41.19, 36.75), 0.0, 1.0)];
        let part = |t: &(&str, Point, f64, f64)| format!("%TO.C,{}*%\n{}", t.0, file(&strokes(&[*t], Face::Top)).replace("M02*\n", ""));
        let all = texts.iter().map(part).collect::<String>() + "M02*\n";
        // Others do not say what belongs to which part.
        let bare = file(&strokes(&texts, Face::Top));
        for file in [all.clone(), HEADER.to_string() + &all, bare] {
            let found = read(&crate::gerber::read(&file), Face::Top);
            assert_eq!(found.iter().map(|w| (w.text.as_str(), w.rot)).collect::<Vec<_>>(), [("Q1", 0.0), ("R3", 90.0), ("U3", 0.0)]);
        }
    }

    #[test]
    fn designators_in_a_ragged_line() {
        // Nearly on one line, and as far apart as letters.
        let texts = [("Q1", (10.0, 10.0), 0.0, 1.0), ("R4", (12.0, 10.11), 0.0, 1.0), ("C12", (14.4, 9.95), 0.0, 1.0)];
        for layer in Face::ALL {
            let mirror = if layer == Face::Bottom { -1.0 } else { 1.0 };
            let texts = texts.map(|(text, at, rot, height)| (text, (mirror * at.0, at.1), rot, height));
            let found = read(&drawn(&texts, layer), layer);
            assert_eq!(found.iter().map(|w| (w.text.as_str(), w.exact)).collect::<Vec<_>>(), [("Q1", true), ("R4", true), ("C12", true)]);
        }
    }

    #[test]
    fn texts_above_each_other() {
        for (dx, dy) in [(0.0, 1.2), (1.01, 1.29), (-1.0, 1.3), (0.5, -1.25), (0.0, 2.0)] {
            for rot in [0.0, 90.0] {
                let turned = if rot == 0.0 { (dx, dy) } else { (-dy, dx) };
                let file = drawn(&[("C2", (10.0, 10.0), rot, 1.0), ("C4", (10.0 + turned.0, 10.0 + turned.1), rot, 1.0)], Face::Top);
                let found: Vec<String> = read(&file, Face::Top).into_iter().map(|w| w.text).collect();
                assert_eq!(found, ["C2", "C4"], "{dx}, {dy} mm at {rot}");
            }
        }
    }

    #[test]
    fn drawings_are_no_letters() {
        // Outlines of parts: a frame, a frame with a notch, corners, a circle of
        // lines, a cross.
        let ring: Vec<Point> =
            (0..=16).map(|k| (30.0 + (f64::from(k) * 22.5).to_radians().cos_(), 0.0 + (f64::from(k) * 22.5).to_radians().sin_())).collect();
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
        let found = read(&crate::gerber::read(&(file + "M02*\n")), Face::Top);
        assert_eq!(found, Vec::new());
    }

    #[test]
    fn designators() {
        let read = |text: &str| designator(&read(&drawn(&[(text, (0.0, 0.0), 0.0, 1.0)], Face::Top), Face::Top).remove(0));
        for text in ["R1", "C105", "SW3", "S5", "J2", "Q10", "LED4", "DS1", "I0B8"] {
            let expected = (!text.starts_with("I0")).then_some(text);
            assert_eq!(read(text).as_deref(), expected, "{text}");
        }
        for text in ["GND", "3V3", "V1.0", "R0", "R 1", "2024"] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
