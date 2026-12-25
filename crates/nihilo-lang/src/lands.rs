//! Pads in rows and grids, and the size they need. Datasheets draw the case and its leads;
//! what the board needs under them follows from IPC-7351.

use crate::parser::Arg;
use crate::read::{Args, Words, mm, too_small, wrong};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Diag, Footprint, Pad, PadKind, PadShape, PasteWindow, Range, RectMm, Unit};

pub const PAD_SHAPES: &Words<PadShape> =
    &[("rect", PadShape::Rect), ("roundrect", PadShape::RoundRect), ("oval", PadShape::Oval), ("circle", PadShape::Circle)];

/// Leads a case may have: more is a slip of the finger, and would only cost time.
const MOST: u32 = 4000;

/// How far solder has to reach beyond a lead: before its tip, behind its heel, beside it.
#[derive(Clone, Copy)]
struct Goals {
    toe: f64,
    heel: f64,
    side: f64,
}

/// Gull wings, density level N.
const WIDE: Goals = Goals { toe: 0.35, heel: 0.35, side: 0.03 };
/// The same up to this pitch: more to the side would leave no mask between two pads.
const FINE: Goals = Goals { toe: 0.35, heel: 0.35, side: -0.02 };
const FINE_PITCH_MM: f64 = 0.5;
/// Leads that end with the case, below it.
const FLAT: Goals = Goals { toe: 0.3, heel: 0.0, side: -0.04 };
/// Tolerance of the board and of the machine that places parts.
const BOARD_MM: f64 = 0.1;
const PLACE_MM: f64 = 0.05;
/// Copper around the hole of a via below a case.
const RING_MM: f64 = 0.15;
/// Side of the part of a thermal pad that gets a window of its own in the stencil.
const WINDOW_MM: f64 = 1.6;
/// Share of a thermal pad that gets paste.
const COVER: f64 = 0.6;

/// Pads of a row, seen from the middle of the case.
#[derive(Clone, Copy)]
struct Row {
    /// Distance between the middles of two rows that face each other.
    apart: f64,
    /// Away from the case, and along the row.
    size: (f64, f64),
    shape: PadShape,
}

fn tolerance(a: &mut Args) -> Result<Range, Diag> {
    let Some(arg) = a.peek().filter(|x| x.num().is_none()) else {
        let one = a.size()?;
        return Ok(Range::new(one, one));
    };
    let r = a.range(Unit::Metre)?;
    let r = Range::new(mm(r.min), mm(r.max));
    if r.min > 0.0 && r.max.is_finite() {
        return Ok(r);
    }
    Err(wrong(arg, "the smallest and the largest length").help("as the drawing gives them, for example `5.8mm..6.2mm`"))
}

fn wide(r: Range) -> f64 {
    r.max - r.min
}

/// The land for leads that end `span` apart, touch the board over `foot` and are `width` wide:
/// distance of its middle from that of the opposite one, length, width.
fn land(span: Range, foot: Range, width: Range, goals: Goals) -> (f64, f64, f64) {
    let round = |v: f64, step: f64| (v / step).round() * step;
    let made = BOARD_MM.powi_(2) + PLACE_MM.powi_(2);
    // Between the heels.
    let (least, most) = (span.min - 2.0 * foot.max, span.max - 2.0 * foot.min);
    // All tolerances at their worst at once do not happen.
    let c = (wide(span).powi_(2) + 2.0 * wide(foot).powi_(2)).sqrt();
    let inner = most - (most - least - c) / 2.0;
    let z = round(span.min + 2.0 * goals.toe + (wide(span).powi_(2) + made).sqrt(), 0.1);
    let g = round(inner - 2.0 * goals.heel - (c * c + made).sqrt(), 0.1).max(0.0);
    let x = round(width.min + 2.0 * goals.side + (wide(width).powi_(2) + made).sqrt(), 0.05);
    ((z + g) / 2.0, (z - g) / 2.0, x)
}

/// What follows `span`.
enum Lead<'a> {
    /// `pad`: the land itself.
    Land { size: (f64, f64), shape: PadShape },
    /// `lead` and `flat`: what touches the board, as the drawing of the case gives it.
    Drawn { foot: Range, width: Range, goals: Goals, at: &'a Arg },
}

impl<'a> Lead<'a> {
    fn read(a: &mut Args<'a>, pitch: f64) -> Result<Lead<'a>, Diag> {
        let flat = a.eat("flat");
        if !flat && !a.eat("lead") {
            a.eat("pad");
            let size = a.size2()?;
            let is_shape = a.peek().and_then(Arg::word).is_some_and(|x| PAD_SHAPES.iter().any(|(w, _)| *w == x));
            let shape = if is_shape { a.one_of("a pad shape", PAD_SHAPES)? } else { PadShape::RoundRect };
            return Ok(Lead::Land { size, shape });
        }
        let at = a.first("the length of a lead that touches the board")?;
        let foot = tolerance(a)?;
        a.eat("x");
        let width = tolerance(a)?;
        let goals = match (flat, pitch <= FINE_PITCH_MM + 1e-9) {
            (true, _) => FLAT,
            (false, true) => FINE,
            (false, false) => WIDE,
        };
        Ok(Lead::Drawn { foot, width, goals, at })
    }

    /// Of rows whose leads end this far apart.
    fn row(&self, (arg, span): (&Arg, Range)) -> Result<Row, Diag> {
        match self {
            Lead::Land { size, shape } if wide(span) == 0.0 => Ok(Row { apart: span.min, size: *size, shape: *shape }),
            Lead::Land { .. } => Err(wrong(arg, "one length: with `pad` it is the distance between the middles of the pads")
                .help("to have the pads worked out from the drawing of the case, write `lead` and the length and width of a lead")),
            Lead::Drawn { foot, at, .. } if 2.0 * foot.max >= span.min => Err(wrong(at, "leads that end before they meet in the middle")
                .help("`lead` and `flat` take the length that touches the board, then the width")),
            Lead::Drawn { foot, width, goals, .. } => {
                let (apart, long, across) = land(span, *foot, *width, *goals);
                Ok(Row { apart, size: (long, across), shape: PadShape::RoundRect })
            }
        }
    }
}

struct Drawn<'f> {
    fp: &'f mut Footprint,
    next: u32,
}

impl Drawn<'_> {
    /// The next number, `out` from the middle in the direction of one of the four sides and
    /// `along` to the right as seen from there.
    fn put(&mut self, side: usize, out: f64, along: f64, (long, across): (f64, f64), shape: PadShape) {
        let (x, y, w, h) = match side {
            0 => (-out, -along, long, across),
            1 => (along, -out, across, long),
            2 => (out, along, long, across),
            _ => (-along, out, across, long),
        };
        let num = self.next.to_string();
        self.next += 1;
        self.fp.pads.push(surface(num, shape, (x, y), (w, h)));
    }

    /// Counter-clockwise, as pins are counted.
    fn row(&mut self, side: usize, count: u32, pitch: f64, row: Row) {
        for i in 0..count {
            self.put(side, row.apart / 2.0, (f64::from(i) - (f64::from(count) - 1.0) / 2.0) * pitch, row.size, row.shape);
        }
    }
}

/// Lengths that a table would give, not those that calculating leaves.
fn neat(v: f64) -> f64 {
    mm(v / 1e3)
}

fn surface(num: String, shape: PadShape, (x, y): (f64, f64), (w, h): (f64, f64)) -> Pad {
    Pad { num, kind: PadKind::Smd, shape, x: neat(x), y: neat(y), w: neat(w), h: neat(h), drill: None, paste: true }
}

fn pads<'a>(a: &mut Args<'a>) -> Result<(&'a Arg, u32), Diag> {
    let arg = a.first("a pin count")?;
    match a.some("a pin count")? {
        n if n > MOST => Err(wrong(arg, &format!("no more than {MOST} pins"))),
        n => Ok((arg, n)),
    }
}

/// `dual`, `quad`, `sot`, `grid` and `thermal`: `false` if it is none of these.
pub fn generate(word: &str, a: &mut Args, fp: &mut Footprint) -> Result<bool, Diag> {
    match word {
        "dual" => dual(a, fp)?,
        "quad" => quad(a, fp)?,
        "sot" => sot(a, fp)?,
        "grid" => grid(a, fp)?,
        "thermal" => thermal(a, fp)?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn pitch(a: &mut Args) -> Result<f64, Diag> {
    a.eat("pitch");
    a.size()
}

fn span<'a>(a: &mut Args<'a>) -> Result<(&'a Arg, Range), Diag> {
    a.eat("span");
    let arg = a.first("the distance from the end of one lead to that of the opposite one")?;
    Ok((arg, tolerance(a)?))
}

/// `dual 20 pitch 0.65mm span 5.8mm pad 1.5mm x 0.4mm [roundrect]`, or
/// `dual 20 pitch 0.65mm span 6.2mm..6.6mm lead 0.45mm..0.75mm x 0.19mm..0.3mm`:
/// pins 1..n/2 down the left side, the rest up the right side.
fn dual(a: &mut Args, fp: &mut Footprint) -> Result<(), Diag> {
    let (arg, count) = pads(a)?;
    if count % 2 != 0 {
        return Err(wrong(arg, "an even pin count").help("draw this footprint with `sot` or with `pad` lines"));
    }
    let pitch = pitch(a)?;
    let span = span(a)?;
    let row = Lead::read(a, pitch)?.row(span)?;
    let mut d = Drawn { fp, next: 1 };
    d.row(0, count / 2, pitch, row);
    d.row(2, count / 2, pitch, row);
    Ok(())
}

/// `quad 48 pitch 0.5mm span 8.8mm..9.2mm lead 0.45mm..0.75mm x 0.17mm..0.27mm`. Not square:
/// `quad 12 x 7` with that many pins at the left and at the bottom, `span 5mm x 3.5mm` from left
/// to right and from bottom to top.
fn quad(a: &mut Args, fp: &mut Footprint) -> Result<(), Diag> {
    let (arg, count) = pads(a)?;
    let (left, bottom) = if a.eat("x") {
        (count, pads(a)?.1)
    } else if count % 4 == 0 {
        (count / 4, count / 4)
    } else {
        let help = "for a case that is not square write the pins at the left and at the bottom, for example `quad 12 x 7`";
        return Err(wrong(arg, "a pin count that four sides can share").help(help));
    };
    let pitch = pitch(a)?;
    let across = span(a)?;
    let up = if a.eat("x") { span(a)? } else { across };
    let lead = Lead::read(a, pitch)?;
    let rows = [lead.row(across)?, lead.row(up)?];
    let mut d = Drawn { fp, next: 1 };
    for (side, count) in [left, bottom, left, bottom].into_iter().enumerate() {
        d.row(side, count, pitch, rows[side % 2]);
    }
    Ok(())
}

/// `sot 5 pitch 0.95mm span 2.6mm..3mm lead 0.3mm..0.6mm x 0.3mm..0.5mm`: two rows on the same
/// raster, of which the right one lacks its middle. With `tab 2.9mm..3.1mm` the right side
/// is a single wide lead, which has the last number.
fn sot(a: &mut Args, fp: &mut Footprint) -> Result<(), Diag> {
    let (arg, count) = pads(a)?;
    let pitch = pitch(a)?;
    let span = span(a)?;
    let lead = Lead::read(a, pitch)?;
    let row = lead.row(span)?;
    let mut d = Drawn { fp, next: 1 };
    if a.eat("tab") {
        let width = tolerance(a)?;
        let tab = match lead {
            Lead::Drawn { foot, goals, at, .. } => Lead::Drawn { foot, width, goals, at }.row(span)?,
            Lead::Land { size, shape } if wide(width) == 0.0 => Row { size: (size.0, width.min), shape, ..row },
            Lead::Land { .. } => return Err(wrong(arg, "a `tab` of one width beside a `pad`")),
        };
        if count < 3 {
            return Err(wrong(arg, "at least 3 pins, the tab included"));
        }
        d.row(0, count - 1, pitch, row);
        d.row(2, 1, pitch, tab);
        return Ok(());
    }
    match count {
        3 => {
            d.row(0, 2, 2.0 * pitch, row);
            d.row(2, 1, pitch, row);
        }
        5 => {
            d.row(0, 3, pitch, row);
            d.row(2, 2, 2.0 * pitch, row);
        }
        _ => {
            return Err(wrong(arg, "3 or 5 pins, or a `tab`").help("two full rows are a `dual`; anything else is drawn with `pad` lines"));
        }
    }
    Ok(())
}

/// Letters of the rows of a grid. Those that look like a number or like another are left out.
const ROWS: &[u8] = b"ABCDEFGHJKLMNPRTUVWY";

/// A, B .. Y, AA, AB .. as JEDEC counts them.
fn letters(mut row: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(ROWS[row % ROWS.len()]);
        match row / ROWS.len() {
            0 => break,
            more => row = more - 1,
        }
    }
    out.iter().rev().map(|b| *b as char).collect()
}

/// `grid 8 x 8 pitch 0.5mm pad 0.25mm [without A1 B2]`: columns and rows of round pads,
/// A1 at the upper left, seen from above.
fn grid(a: &mut Args, fp: &mut Footprint) -> Result<(), Diag> {
    let (arg, columns) = pads(a)?;
    a.eat("x");
    let (_, rows) = pads(a)?;
    if columns * rows > MOST {
        return Err(wrong(arg, &format!("no more than {MOST} balls")));
    }
    let across = pitch(a)?;
    let down = if a.eat("x") { a.size()? } else { across };
    a.eat("pad");
    let size = a.size()?;
    let mut balls = Vec::new();
    for row in 0..rows {
        for column in 0..columns {
            let x = (f64::from(column) - (f64::from(columns) - 1.0) / 2.0) * across;
            let y = ((f64::from(rows) - 1.0) / 2.0 - f64::from(row)) * down;
            balls.push(surface(format!("{}{}", letters(row as usize), column + 1), PadShape::Circle, (x, y), (size, size)));
        }
    }
    if a.eat("without") {
        while let Some(arg) = a.peek() {
            let name = a.next("a ball")?.called().unwrap_or_default();
            let Some(i) = balls.iter().position(|b| b.num == name) else {
                return Err(wrong(
                    arg,
                    &format!("a ball of this grid that is not named yet, such as `{}`", balls.first().map_or("A1", |b| &b.num)),
                ));
            };
            balls.remove(i);
        }
    }
    fp.pads.extend(balls);
    Ok(())
}

/// How many beside each other, as `3 x 3`.
fn many(a: &mut Args, what: &str) -> Result<Option<(u32, u32)>, Diag> {
    let Some(arg) = a.peek().filter(|x| x.num().is_some()) else { return Ok(None) };
    let across = a.some(what)?;
    a.eat("x");
    let down = a.some(what)?;
    if across.max(down) > 50 {
        return Err(wrong(arg, "no more than 50 beside each other"));
    }
    Ok(Some((across, down)))
}

/// `thermal 49 2.7mm x 2.7mm [at 0mm 0mm] [paste 2 x 2] [cover 60%] [vias [3 x 3] [pitch 1mm] [drill 0.3mm]]`:
/// a large pad below the case.
fn thermal(a: &mut Args, fp: &mut Footprint) -> Result<(), Diag> {
    let arg = a.next("a pad number")?;
    let num = arg.called().ok_or_else(|| wrong(arg, "a pad number"))?.to_string();
    let (w, h) = a.size2()?;
    let (x, y) = a.at_or_origin()?;
    let by_size = |mm: f64| ((mm / WINDOW_MM).ceil().max(1.0) as u32).min(50);
    let windows = if a.eat("paste") { many(a, "a number of windows")? } else { None };
    let (nx, ny) = windows.unwrap_or((by_size(w), by_size(h)));
    let cover = if a.eat("cover") {
        let arg = a.first("a share of the pad")?;
        let share = a.positive(Unit::Percent)?;
        if share > 1.0 {
            return Err(wrong(arg, "a share of the pad, at most 100%"));
        }
        share
    } else {
        COVER
    };
    let pad = fp.pads.len();
    fp.pads.push(Pad { paste: false, ..surface(num.clone(), PadShape::Rect, (x, y), (w, h)) });
    // Evenly spread: half a gap at the rim, so that the gaps between two are the widest.
    let place = |i: u32, n: u32, size: f64| (f64::from(i) + 0.5) * size / f64::from(n) - size / 2.0;
    let (dx, dy) = (w * cover.sqrt() / f64::from(nx) / 2.0, h * cover.sqrt() / f64::from(ny) / 2.0);
    for (i, j) in (0..ny).flat_map(|j| (0..nx).map(move |i| (i, j))) {
        let (cx, cy) = (x + place(i, nx, w), y - place(j, ny, h));
        fp.windows.push(PasteWindow { pad, area: RectMm { x0: neat(cx - dx), y0: neat(cy - dy), x1: neat(cx + dx), y1: neat(cy + dy) } });
    }
    let Some(at) = a.peek().filter(|_| a.eat("vias")) else { return Ok(()) };
    let count = many(a, "a number of vias")?;
    let given = if a.eat("pitch") { Some(a.size()?) } else { None };
    let drill = if a.eat("drill") { a.size()? } else { 0.3 };
    let size = drill + 2.0 * RING_MM;
    let holes: Vec<(f64, f64)> = match count {
        // Where the gaps between the windows cross no paste lies over the hole.
        None if given.is_none() => {
            let cross = |k: u32, n: u32, size: f64| f64::from(k) * size / f64::from(n) - size / 2.0;
            (1..ny).flat_map(|j| (1..nx).map(move |i| (i, j))).map(|(i, j)| (cross(i, nx, w), -cross(j, ny, h))).collect()
        }
        None => {
            return Err(Diag::error("E021", "`pitch` needs to know how many vias").at(&at.span).help("for example `vias 3 x 3 pitch 1mm`"));
        }
        Some((nx, ny)) => {
            let step = |i: u32, n: u32, size: f64| match given {
                Some(pitch) => (f64::from(i) - (f64::from(n) - 1.0) / 2.0) * pitch,
                None => place(i, n, size),
            };
            (0..ny).flat_map(|j| (0..nx).map(move |i| (i, j))).map(|(i, j)| (step(i, nx, w), -step(j, ny, h))).collect()
        }
    };
    if holes.is_empty() {
        let help = "with one window there is no gap between windows; say how many vias, for example `vias 2 x 2`";
        return Err(Diag::error("E021", "there is no place for vias beside the paste").at(&at.span).help(help));
    }
    if let Some((vx, vy)) = holes.iter().find(|(vx, vy)| vx.abs() + size / 2.0 > w / 2.0 + 1e-6 || vy.abs() + size / 2.0 > h / 2.0 + 1e-6) {
        let far = vx.abs().max(vy.abs());
        return Err(
            too_small(at, "a pad that holds its vias", far / 1e3, Unit::Metre).help("take fewer vias, a smaller pitch or a smaller drill")
        );
    }
    for (vx, vy) in holes {
        let hole = Some((drill, drill));
        fp.pads.push(Pad {
            kind: PadKind::Via,
            drill: hole,
            paste: false,
            ..surface(num.clone(), PadShape::Circle, (x + vx, y + vy), (size, size))
        });
    }
    Ok(())
}
