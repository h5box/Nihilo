//! Reads Gerber files: RS-274X with the X2 attributes, and the older codes that
//! programs still write.

use nihilo_ir::math::Exact as _;
mod macros;

use crate::geometry::{arc, distance, filled, mapped, moved, points, reflected, sweep, trace, turned};
use macros::{Macro, disc, rect, regular};
use nihilo_geom::exact::{Edge, Ring};
use nihilo_geom::{Point, Shape, TOLERANCE_MM, subtract, union};
use nihilo_ir::Polygon;
use std::collections::BTreeMap;

/// Corners of all areas of a layer. The busiest copper of real boards has some hundred
/// thousand, the busiest drawing we know 1.7 million.
const MAX_POINTS: usize = 2_500_000;
const MAX_APERTURES: usize = 20_000;

/// One layer as its file draws it.
#[derive(Clone, Debug, Default)]
pub struct Image {
    pub objects: Vec<Object>,
    /// What the attributes of the file say; objects refer to it by index.
    pub labels: Vec<Label>,
    /// `.FileFunction` and its like, without the dot.
    pub attributes: Vec<(String, Vec<String>)>,
    pub problems: Vec<Problem>,
    /// Line that turns dark and light of the whole image around (IPNEG).
    pub inverted: Option<usize>,
}

/// Something in a file that is wrong or that this reader does not know.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub line: usize,
    pub what: String,
    /// The rest of the file cannot be trusted.
    pub fatal: bool,
}

#[derive(Clone, Debug)]
pub struct Object {
    /// Otherwise it takes away what was drawn before.
    pub dark: bool,
    pub form: Form,
    /// What it covers. Areas do not overlap.
    pub area: Vec<Polygon>,
    pub label: usize,
}

#[derive(Clone, Debug)]
pub enum Form {
    Flash(Point),
    Stroke(Edge, f64),
    Region(Vec<Ring>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Label {
    /// Of the aperture: `ViaPad`, `SMDPad`, `Profile`.
    pub function: Option<String>,
    /// Designator of the part the object belongs to.
    pub part: Option<String>,
    /// Number of the pad, and what the pin is called.
    pub pin: Option<(String, Option<String>)>,
    pub net: Option<String>,
}

#[derive(Clone)]
struct Aperture {
    area: Vec<Polygon>,
    /// Diameter, if it is a disc.
    disc: Option<f64>,
    block: Option<Vec<Object>>,
    function: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Line,
    Arc { ccw: bool },
}

/// Objects that are drawn later, several times.
enum Frame {
    Repeat { x: usize, y: usize, step: Point },
    Block(u32),
}

struct Reader {
    image: Image,
    /// Millimetres per unit of the file.
    unit: Option<f64>,
    /// Digits before and after the point of X and of Y.
    format: Option<[(usize, usize); 2]>,
    trailing_omitted: bool,
    incremental: bool,
    macros: BTreeMap<String, Macro>,
    apertures: BTreeMap<u32, Aperture>,
    current: Option<u32>,
    at: Point,
    mode: Mode,
    /// Whether an arc may cover more than a quarter; None: the file does not say.
    multi: Option<bool>,
    operation: u32,
    region: Option<Vec<Ring>>,
    dark: bool,
    mirror: (bool, bool),
    rotation: f64,
    scaling: f64,
    frames: Vec<(Frame, Vec<Object>)>,
    aperture_attributes: BTreeMap<String, Vec<String>>,
    object_attributes: BTreeMap<String, Vec<String>>,
    points: usize,
    line: usize,
    ended: bool,
}

type Read = Result<(), String>;

pub fn read(text: &str) -> Image {
    let mut r = Reader {
        image: Image { labels: vec![Label::default()], ..Image::default() },
        unit: None,
        format: None,
        trailing_omitted: false,
        incremental: false,
        macros: BTreeMap::new(),
        apertures: BTreeMap::new(),
        current: None,
        at: (0.0, 0.0),
        mode: Mode::Line,
        multi: None,
        operation: 2,
        region: None,
        dark: true,
        mirror: (false, false),
        rotation: 0.0,
        scaling: 1.0,
        frames: Vec::new(),
        aperture_attributes: BTreeMap::new(),
        object_attributes: BTreeMap::new(),
        points: 0,
        line: 1,
        ended: false,
    };
    r.unit = unit_ahead(text);
    if let Err(what) = r.file(text) {
        r.image.problems.push(Problem { line: r.line, what, fatal: true });
    }
    r.image
}

/// Old files define apertures before they state the unit.
fn unit_ahead(text: &str) -> Option<f64> {
    let units = [("MOMM", 1.0), ("MOIN", 25.4), ("G71*", 1.0), ("G70*", 25.4)];
    units.iter().filter_map(|(code, mm)| Some((text.find(code)?, *mm))).min_by_key(|(at, _)| *at).map(|(_, mm)| mm)
}

impl Reader {
    fn file(&mut self, text: &str) -> Read {
        let mut extended: Option<Vec<String>> = None;
        let mut block = String::new();
        let mut comment = false;
        for c in text.chars() {
            match c {
                '\n' => self.line += 1,
                '\r' => {}
                '%' if !comment => {
                    // Some files forget the asterisk before the closing `%`.
                    if let Some(mut blocks) = extended.take() {
                        blocks.push(std::mem::take(&mut block));
                        self.extended(blocks)?;
                    } else {
                        if !block.trim().is_empty() {
                            return Err(format!("`{}` without an asterisk at its end", shown(&block)));
                        }
                        block.clear();
                        extended = Some(Vec::new());
                    }
                }
                '*' => {
                    let done = std::mem::take(&mut block);
                    comment = false;
                    match &mut extended {
                        Some(blocks) => blocks.push(done),
                        None => self.block(done.trim())?,
                    }
                    if self.ended {
                        return self.finish();
                    }
                }
                _ => {
                    block.push(c);
                    comment = comment || extended.is_none() && block.len() < 16 && is_comment(&block);
                }
            }
        }
        let rest = block.trim();
        if !rest.is_empty() || extended.is_some() {
            return Err("the file ends in the middle of a command".into());
        }
        Err("the file has no end mark (M02): it is cut off".into())
    }

    fn finish(&mut self) -> Read {
        while !self.frames.is_empty() {
            self.close_frame()?;
        }
        if self.region.is_some() {
            return Err("the file ends inside a region".into());
        }
        Ok(())
    }

    fn odd(&mut self, what: String) {
        // One of a kind is enough to know.
        if self.image.problems.len() < 20 && !self.image.problems.iter().any(|p| p.what == what) {
            self.image.problems.push(Problem { line: self.line, what, fatal: false });
        }
    }

    /// Millimetres per unit.
    fn mm(&mut self) -> f64 {
        if self.unit.is_none() {
            self.odd("the file does not say its unit (MOMM or MOIN); as in old files, it is taken for inches".into());
        }
        *self.unit.get_or_insert(25.4)
    }

    // ---- commands between percent signs ----

    fn extended(&mut self, blocks: Vec<String>) -> Read {
        let mut blocks = blocks.into_iter();
        while let Some(raw) = blocks.next() {
            let block = raw.trim();
            if let Some(name) = block.strip_prefix("AM") {
                let body: Vec<String> = blocks.by_ref().map(|b| b.split_whitespace().collect()).collect();
                // Aperture definitions are read without their blanks, too.
                self.macros.insert(name.split_whitespace().collect(), Macro::parse(&body)?);
                return Ok(());
            }
            if !block.is_empty() {
                self.command(block)?;
            }
        }
        Ok(())
    }

    fn command(&mut self, block: &str) -> Read {
        if block.starts_with(['T']) && block.is_char_boundary(2) {
            return self.attribute(block);
        }
        let block: String = block.split_whitespace().collect();
        if !block.is_char_boundary(2) {
            return Err(format!("`{}` is not known", shown(&block)));
        }
        let (code, rest) = block.split_at(2);
        match code {
            "FS" => self.format(rest),
            "MO" => match rest {
                "MM" => self.set_unit(1.0),
                "IN" => self.set_unit(25.4),
                _ => Err(format!("unit `{}` is not known", shown(rest))),
            },
            "AD" => self.define(rest),
            "LP" => {
                self.dark = match rest {
                    "D" => true,
                    "C" => false,
                    _ => return Err(format!("polarity `{}` is not known", shown(rest))),
                };
                Ok(())
            }
            "LM" => {
                self.mirror = (rest.contains('X'), rest.contains('Y'));
                Ok(())
            }
            "LR" => {
                self.rotation = decimal(rest)?;
                Ok(())
            }
            "LS" => {
                self.scaling = decimal(rest)?;
                if self.scaling > 0.0 { Ok(()) } else { Err(format!("scale factor `{rest}`")) }
            }
            "SR" => self.repeat(rest),
            "AB" => self.aperture_block(rest),
            // Names, for reading by people.
            "IN" | "LN" => Ok(()),
            "IP" if rest == "POS" => Ok(()),
            // The characters of the file are ASCII.
            "IC" if rest == "AS" => Ok(()),
            "IP" if rest == "NEG" => {
                self.image.inverted = Some(self.line);
                Ok(())
            }
            "IP" => Err(format!("polarity `{rest}`")),
            "AS" if rest == "AXBY" => Ok(()),
            "IR" | "MI" | "OF" | "SF" if is_neutral(code, rest) => Ok(()),
            "AS" | "IR" | "MI" | "OF" | "SF" => Err(format!("`{block}` moves the whole image, which is not supported")),
            // Old files switch units and notation here, too.
            _ if code.starts_with(['G', 'D', 'M', 'X', 'Y']) => self.block(&block),
            _ => Err(format!("`{}` is not known", shown(&block))),
        }
    }

    fn set_unit(&mut self, mm: f64) -> Read {
        self.unit = Some(mm);
        Ok(())
    }

    /// `LAX46Y46`: leading zeros omitted, absolute, 4 digits before the point
    /// and 6 behind it.
    fn format(&mut self, rest: &str) -> Read {
        let bad = || format!("`FS{}` is no format", shown(rest));
        let head = rest.split(['X', 'Y']).next().unwrap_or_default();
        self.trailing_omitted = head.contains('T');
        self.incremental = head.contains('I');
        let digits = |axis: char| -> Option<(usize, usize)> {
            let mut d = rest.split(axis).nth(1)?.chars().map(|c| c.to_digit(10));
            Some((d.next()?? as usize, d.next()?? as usize))
        };
        let x = digits('X').ok_or_else(bad)?;
        self.format = Some([x, digits('Y').unwrap_or(x)]);
        Ok(())
    }

    /// `D12C,0.5X0.3`
    fn define(&mut self, rest: &str) -> Read {
        let mm = self.mm();
        let bad = || format!("`AD{}` defines no aperture", shown(rest));
        let digits = rest.strip_prefix('D').ok_or_else(bad)?;
        let end = digits.find(|c: char| !c.is_ascii_digit()).ok_or_else(bad)?;
        let number: u32 = digits[..end].parse().map_err(|_| bad())?;
        let (name, values) = digits[end..].split_once(',').unwrap_or((&digits[end..], ""));
        let numbers = values.split(['X', 'x']).filter(|v| !v.is_empty()).map(decimal);
        let values = numbers.collect::<Result<Vec<f64>, String>>()?;
        if self.apertures.len() >= MAX_APERTURES {
            return Err(format!("more than {MAX_APERTURES} apertures"));
        }
        let (area, round) = self.shape(name, &values, mm)?;
        let function = self.aperture_attributes.get("AperFunction").and_then(|f| f.first()).cloned();
        self.apertures.insert(number, Aperture { area, disc: round, block: None, function });
        Ok(())
    }

    /// The area of an aperture around the origin, and its diameter if a pen of
    /// this shape leaves a line with round ends.
    fn shape(&self, name: &str, values: &[f64], mm: f64) -> Result<(Vec<Polygon>, Option<f64>), String> {
        let at = |i: usize| values.get(i).copied().unwrap_or(0.0) * mm;
        let hole = |first: usize| match (at(first), at(first + 1)) {
            (d, 0.0) => disc((0.0, 0.0), d),
            (w, h) => rect((0.0, 0.0), (w, h)),
        };
        if values.iter().any(|v| v.abs() * mm > 1e5) {
            return Err(format!("aperture `{name}` is larger than any board"));
        }
        let (area, hole, round) = match name {
            "C" => (disc((0.0, 0.0), at(0)), hole(1), Some(at(0))),
            "R" => (rect((0.0, 0.0), (at(0), at(1))), hole(2), None),
            "O" => {
                let size = (at(0), at(1));
                let round = Shape::rect((0.0, 0.0), size, 0.0, f64::INFINITY).polygon(TOLERANCE_MM);
                let area = if size.0 > 0.0 && size.1 > 0.0 { vec![round.into()] } else { Vec::new() };
                (area, hole(2), None)
            }
            "P" => {
                let corners = values.get(1).copied().unwrap_or(0.0);
                if !(3.0..=12.0).contains(&corners) {
                    return Err(format!("a polygon with {corners} corners as aperture"));
                }
                let rotation = values.get(2).copied().unwrap_or(0.0);
                (regular(corners as usize, at(0), rotation), hole(3), None)
            }
            _ => {
                let defined = self.macros.get(name).ok_or_else(|| format!("aperture macro `{}` is not defined", shown(name)))?;
                (defined.draw(values, mm)?, Vec::new(), None)
            }
        };
        let area = if hole.is_empty() { area } else { subtract(&area, &hole) };
        Ok((area, round))
    }

    /// `X3Y2I5.0J4.0` begins, nothing or `X1Y1` ends.
    fn repeat(&mut self, rest: &str) -> Read {
        if matches!(self.frames.last(), Some((Frame::Repeat { .. }, _))) {
            self.close_frame()?;
        }
        let mm = self.mm();
        let words = words(rest)?;
        let number = |letter: char| -> Result<f64, String> {
            let found = words.iter().find(|(l, _)| *l == letter);
            found.map_or(Ok(0.0), |(_, v)| decimal(v))
        };
        let (x, y) = (number('X')?.max(1.0), number('Y')?.max(1.0));
        if x * y > 1.0 {
            if x * y > MAX_POINTS as f64 {
                return Err(format!("{x} x {y} repetitions"));
            }
            let step = (number('I')? * mm, number('J')? * mm);
            self.frames.push((Frame::Repeat { x: x as usize, y: y as usize, step }, Vec::new()));
        }
        Ok(())
    }

    /// `D12` begins, nothing ends.
    fn aperture_block(&mut self, rest: &str) -> Read {
        if rest.is_empty() {
            return if self.frames.iter().any(|(f, _)| matches!(f, Frame::Block(_))) {
                while matches!(self.frames.last(), Some((Frame::Repeat { .. }, _))) {
                    self.close_frame()?;
                }
                self.close_frame()
            } else {
                Err("an aperture block ends that never began".into())
            };
        }
        let number = rest.strip_prefix('D').and_then(|n| n.parse().ok()).ok_or_else(|| format!("`AB{}`", shown(rest)))?;
        if self.frames.len() > 20 {
            return Err("aperture blocks in aperture blocks, more than 20 deep".into());
        }
        self.frames.push((Frame::Block(number), Vec::new()));
        Ok(())
    }

    fn close_frame(&mut self) -> Read {
        match self.frames.pop() {
            Some((Frame::Block(number), objects)) => {
                let aperture = Aperture { area: Vec::new(), disc: None, block: Some(objects), function: None };
                self.apertures.insert(number, aperture);
            }
            Some((Frame::Repeat { x, y, step }, objects)) => {
                for i in 0..x * y {
                    // Columns first, as the format prescribes: it matters where
                    // a repetition takes away from another.
                    let by = ((i / y) as f64 * step.0, (i % y) as f64 * step.1);
                    for o in &objects {
                        self.put(o.clone().moved(by))?;
                    }
                }
            }
            None => {}
        }
        Ok(())
    }

    // ---- attributes ----

    /// `TF.FileFunction,Copper,L1,Top`
    fn attribute(&mut self, block: &str) -> Read {
        let (code, rest) = block.split_at(2);
        let mut fields = rest.split(',').map(|f| unescaped(f.trim()));
        let name = fields.next().unwrap_or_default();
        let name = name.strip_prefix('.').unwrap_or(&name).to_string();
        let values: Vec<String> = fields.collect();
        match code {
            "TF" => self.image.attributes.push((name, values)),
            "TA" => {
                self.aperture_attributes.insert(name, values);
            }
            "TO" => {
                self.object_attributes.insert(name, values);
                self.relabel();
            }
            "TD" if name.is_empty() => {
                self.aperture_attributes.clear();
                self.object_attributes.clear();
                self.relabel();
            }
            "TD" => {
                self.aperture_attributes.remove(&name);
                self.object_attributes.remove(&name);
                self.relabel();
            }
            _ => return Err(format!("`{}` is not known", shown(block))),
        }
        Ok(())
    }

    fn relabel(&mut self) {
        let first = |name: &str| self.object_attributes.get(name).and_then(|v| v.first()).filter(|v| !v.is_empty()).cloned();
        let pin = self.object_attributes.get("P").filter(|p| p.len() > 1);
        let label = Label {
            function: None,
            part: pin.map(|p| p[0].clone()).or_else(|| first("C")),
            pin: pin.map(|p| (p[1].clone(), p.get(2).filter(|n| !n.is_empty()).cloned())),
            net: first("N").filter(|n| n != "N/C"),
        };
        self.label(label);
    }

    fn label(&mut self, label: Label) {
        if self.image.labels.last() != Some(&label) {
            self.image.labels.push(label);
        }
    }

    /// The label of an object drawn now, with the function of its aperture.
    fn label_for(&mut self, function: Option<String>) -> usize {
        let last = self.image.labels.last().cloned().unwrap_or_default();
        self.label(Label { function, ..last });
        self.image.labels.len() - 1
    }

    // ---- drawing ----

    fn block(&mut self, block: &str) -> Read {
        if block.is_empty() {
            return Ok(());
        }
        if is_comment(block) {
            // KiCad hides attributes from old readers in comments.
            let text = block.trim_start_matches(['G', '0', '4']).trim_start();
            if let Some(attribute) = text.strip_prefix("#@!") {
                let attribute = attribute.trim_start();
                if attribute.starts_with('T') && attribute.is_char_boundary(2) {
                    return self.attribute(attribute);
                }
            }
            return Ok(());
        }
        let block: String = block.split_whitespace().collect();
        let mut to = [None, None];
        let mut offset = [0.0, 0.0];
        let mut operation = None;
        let mut moves = false;
        for (letter, value) in words(&block)? {
            let code = || value.parse::<u32>().map_err(|_| format!("`{letter}{value}` is not known"));
            match letter {
                'G' => self.function(code()?)?,
                'X' | 'Y' => {
                    let axis = usize::from(letter == 'Y');
                    if to[axis].replace(self.coordinate(&value, axis)?).is_some() {
                        return Err(format!("`{}` names two places", shown(&block)));
                    }
                    moves = true;
                }
                'I' | 'J' => {
                    let axis = usize::from(letter == 'J');
                    offset[axis] = self.coordinate(&value, axis)?;
                }
                'D' => match code()? {
                    d @ 1..=3 => operation = Some(d),
                    0 => return Err("`D00` is not known".into()),
                    d => self.current = Some(d),
                },
                'M' => match code()? {
                    0 | 2 | 30 => self.ended = true,
                    1 => {}
                    m => self.odd(format!("`M{m:02}` is not known")),
                },
                'N' => {}
                _ => return Err(format!("`{}` is not known", shown(&block))),
            }
        }
        if operation.is_none() && !moves {
            return Ok(());
        }
        // Old files leave the operation out when it stays the same.
        self.operation = operation.unwrap_or(self.operation);
        let axis = |to: Option<f64>, at: f64| match to {
            Some(v) if self.incremental => at + v,
            Some(v) => v,
            None => at,
        };
        let to = (axis(to[0], self.at.0), axis(to[1], self.at.1));
        self.operate(to, (offset[0], offset[1]))
    }

    fn function(&mut self, code: u32) -> Read {
        match code {
            1 => self.mode = Mode::Line,
            2 => self.mode = Mode::Arc { ccw: false },
            3 => self.mode = Mode::Arc { ccw: true },
            // Move, select, prepare: said by the D codes alone.
            0 | 54 | 55 => {}
            36 => {
                if self.region.is_some() {
                    return Err("a region begins inside a region".into());
                }
                self.region = Some(Vec::new());
            }
            37 => self.close_region()?,
            70 => self.unit = Some(25.4),
            71 => self.unit = Some(1.0),
            74 => self.multi = Some(false),
            75 => self.multi = Some(true),
            90 => self.incremental = false,
            91 => self.incremental = true,
            other => return Err(format!("`G{other:02}` is not known")),
        }
        Ok(())
    }

    /// A length in millimetres.
    fn coordinate(&mut self, value: &str, axis: usize) -> Result<f64, String> {
        let mm = self.mm();
        let on_board = |v: f64| if v.abs() > 1e5 { Err(format!("coordinate `{}` lies outside any board", shown(value))) } else { Ok(v) };
        if value.contains('.') {
            return on_board(decimal(value)? * mm);
        }
        let Some(format) = self.format else {
            return Err("the file does not say its number format (FS), so the scale is not known".into());
        };
        let (whole, fraction) = format[axis];
        let (sign, digits) = match value.as_bytes().first() {
            Some(b'-') => (-1.0, &value[1..]),
            Some(b'+') => (1.0, &value[1..]),
            _ => (1.0, value),
        };
        let missing = if self.trailing_omitted { (whole + fraction).saturating_sub(digits.len()) } else { 0 };
        let number: f64 = digits.parse().map_err(|_| format!("`{}` is no coordinate", shown(value)))?;
        on_board(sign * number * 10f64.powi_(missing as i32 - fraction as i32) * mm)
    }

    fn operate(&mut self, to: Point, offset: Point) -> Read {
        let from = std::mem::replace(&mut self.at, to);
        if self.region.is_some() {
            return self.contour(from, to, offset);
        }
        match self.operation {
            1 => {
                let edge = self.edge(from, to, offset)?;
                self.stroke(edge)
            }
            3 => self.flash(to),
            _ => Ok(()),
        }
    }

    fn contour(&mut self, from: Point, to: Point, offset: Point) -> Read {
        match self.operation {
            1 => {
                let edge = self.edge(from, to, offset)?;
                self.count(points(&edge).len())?;
                let region = self.region.get_or_insert_default();
                match region.last_mut() {
                    Some(ring) => ring.push(edge),
                    None => region.push(vec![edge]),
                }
                Ok(())
            }
            2 => {
                let region = self.region.get_or_insert_default();
                // A move to where the pen already is does not end a contour.
                let open = region.last().and_then(|r| r.first()).is_some_and(|e| distance(e.from, from) > 1e-6);
                if !(open && distance(from, to) < 1e-6) {
                    region.push(Vec::new());
                }
                Ok(())
            }
            _ => Err("a flash inside a region".into()),
        }
    }

    fn close_region(&mut self) -> Read {
        let Some(mut rings) = self.region.take() else {
            return Err("a region ends that never began".into());
        };
        rings.retain(|r| !r.is_empty());
        let mut area = Vec::new();
        for ring in &rings {
            // EasyEDA leaves the line that closes a contour to the reader.
            let line: Vec<Point> = ring.iter().flat_map(points).collect();
            let new = filled(line)?;
            area = if area.is_empty() { new } else { union(&area, &new) };
        }
        let function = self.aperture_attributes.get("AperFunction").and_then(|f| f.first()).cloned();
        let label = self.label_for(function);
        self.put(Object { dark: self.dark, form: Form::Region(rings), area, label })
    }

    fn edge(&mut self, from: Point, to: Point, offset: Point) -> Result<Edge, String> {
        let line = Edge { from, to, arc: None };
        let Mode::Arc { ccw } = self.mode else { return Ok(line) };
        let whole = arc(from, to, (from.0 + offset.0, from.1 + offset.1), ccw);
        let misses = |e: &Edge| e.arc.map_or(f64::INFINITY, |(c, _)| (distance(to, c.centre) - c.radius).abs());
        if self.multi != Some(false) && (self.multi.is_some() || offset.0 < 0.0 || offset.1 < 0.0) {
            if offset == (0.0, 0.0) {
                return Ok(line);
            }
            return Ok(self.checked(whole, misses(&whole)));
        }
        // Offsets without signs: of the four centres the one is meant that both
        // ends are equally far from and that gives at most a quarter.
        if from == to {
            return Ok(line);
        }
        let signs = [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
        let quarters = signs.map(|(x, y)| arc(from, to, (from.0 + x * offset.0, from.1 + y * offset.1), ccw));
        let fits = |e: &&Edge| e.sweep().abs() <= std::f64::consts::FRAC_PI_2 + 0.01;
        let best = quarters.iter().filter(fits).min_by(|a, b| misses(a).total_cmp(&misses(b)));
        if self.multi.is_none() && best.is_none_or(|b| misses(b) > misses(&whole) + 0.001) {
            return Ok(self.checked(whole, misses(&whole)));
        }
        let best = *best.ok_or("an arc of more than a quarter where the file allows only quarters")?;
        Ok(self.checked(best, misses(&best)))
    }

    /// An arc whose ends are not equally far from its centre is drawn anyway.
    fn checked(&mut self, arc: Edge, misses: f64) -> Edge {
        if misses > 0.1 {
            self.odd(format!("the ends of an arc differ by {misses:.2} mm in their radius"));
        }
        arc
    }

    fn aperture(&self) -> Result<&Aperture, String> {
        let number = self.current.ok_or("something is drawn before an aperture is chosen")?;
        self.apertures.get(&number).ok_or_else(|| format!("aperture D{number} is used but not defined"))
    }

    fn stroke(&mut self, edge: Edge) -> Read {
        let aperture = self.aperture()?.clone();
        if aperture.block.is_some() {
            return Err("a line drawn with an aperture block".into());
        }
        let label = self.label_for(aperture.function.clone());
        let (width, area) = match aperture.disc {
            Some(d) => (d * self.scaling, trace(&edge, d * self.scaling)),
            None => {
                let pen = self.formed(&aperture.area);
                let line = points(&edge);
                let parts: Vec<Polygon> = line.windows(2).flat_map(|w| sweep(&pen, w[0], w[1])).collect();
                let bounds = nihilo_geom::bounds(&pen);
                let width = bounds.map_or(0.0, |b| (b.max.0 - b.min.0).min(b.max.1 - b.min.1));
                (width, union(&parts, &[]))
            }
        };
        self.put(Object { dark: self.dark, form: Form::Stroke(edge, width), area, label })
    }

    fn flash(&mut self, at: Point) -> Read {
        let aperture = self.aperture()?.clone();
        if let Some(objects) = aperture.block {
            for o in objects {
                let o = self.formed_object(o);
                self.put(Object { dark: o.dark == self.dark, ..o.moved(at) })?;
            }
            return Ok(());
        }
        let label = self.label_for(aperture.function);
        let area = moved(&self.formed(&aperture.area), at);
        self.put(Object { dark: self.dark, form: Form::Flash(at), area, label })
    }

    /// Mirrored, turned and scaled as LM, LR and LS ask.
    fn form(&self, p: Point) -> Point {
        let p = (if self.mirror.0 { -p.0 } else { p.0 }, if self.mirror.1 { -p.1 } else { p.1 });
        turned((p.0 * self.scaling, p.1 * self.scaling), self.rotation)
    }

    fn formed(&self, area: &[Polygon]) -> Vec<Polygon> {
        if self.mirror == (false, false) && self.rotation == 0.0 && self.scaling == 1.0 {
            return area.to_vec();
        }
        let f = |p| self.form(p);
        if self.mirror.0 != self.mirror.1 { reflected(area, f) } else { mapped(area, f) }
    }

    fn formed_object(&self, o: Object) -> Object {
        let flips = self.mirror.0 != self.mirror.1;
        let edge = |e: &Edge| {
            let mut new = Edge { from: self.form(e.from), to: self.form(e.to), arc: None };
            if let Some((c, ccw)) = e.arc {
                new = arc(new.from, new.to, self.form(c.centre), ccw != flips);
            }
            new
        };
        let form = match &o.form {
            Form::Flash(p) => Form::Flash(self.form(*p)),
            Form::Stroke(e, width) => Form::Stroke(edge(e), width * self.scaling),
            Form::Region(rings) => Form::Region(rings.iter().map(|r| r.iter().map(edge).collect()).collect()),
        };
        Object { area: self.formed(&o.area), form, ..o }
    }

    fn count(&mut self, more: usize) -> Read {
        self.points += more + 1;
        if self.points > MAX_POINTS { Err("more is drawn than a board can hold".into()) } else { Ok(()) }
    }

    fn put(&mut self, o: Object) -> Read {
        self.count(o.area.iter().map(|p| p.outer.len() + p.holes.iter().map(Vec::len).sum::<usize>()).sum())?;
        match self.frames.last_mut() {
            Some((_, objects)) => objects.push(o),
            None => self.image.objects.push(o),
        }
        Ok(())
    }
}

impl Object {
    fn moved(self, by: Point) -> Object {
        let shift = |p: Point| (p.0 + by.0, p.1 + by.1);
        let edge = |e: &Edge| {
            let centre = |(c, ccw): (nihilo_geom::exact::Circle, bool)| (nihilo_geom::exact::Circle { centre: shift(c.centre), ..c }, ccw);
            Edge { from: shift(e.from), to: shift(e.to), arc: e.arc.map(centre) }
        };
        let form = match &self.form {
            Form::Flash(p) => Form::Flash(shift(*p)),
            Form::Stroke(e, width) => Form::Stroke(edge(e), *width),
            Form::Region(rings) => Form::Region(rings.iter().map(|r| r.iter().map(edge).collect()).collect()),
        };
        Object { area: moved(&self.area, by), form, ..self }
    }
}

impl Image {
    /// Values of an attribute of the file.
    pub fn attribute(&self, name: &str) -> Option<&[String]> {
        self.attributes.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v.as_slice())
    }

    pub fn label(&self, o: &Object) -> &Label {
        &self.labels[o.label]
    }

    /// Everything that is dark in the end.
    pub fn area(&self) -> Vec<Polygon> {
        // What a run of objects does to the picture before it: it takes away
        // `clear`, then adds `dark`. Joining neighbours in pairs keeps the work
        // small even if polarity changes ten thousand times.
        let mut runs: Vec<(Vec<Polygon>, Vec<Polygon>)> = Vec::new();
        for run in self.objects.chunk_by(|a, b| a.dark == b.dark) {
            let area = joined(run);
            runs.push(if run[0].dark { (Vec::new(), area) } else { (area, Vec::new()) });
        }
        while runs.len() > 1 {
            let join = |pair: &[(Vec<Polygon>, Vec<Polygon>)]| match pair {
                [(clear_a, dark_a), (clear_b, dark_b)] => (union(clear_a, clear_b), union(&subtract(dark_a, clear_b), dark_b)),
                _ => pair[0].clone(),
            };
            runs = runs.chunks(2).map(join).collect();
        }
        runs.pop().map(|(_, dark)| dark).unwrap_or_default()
    }
}

/// The area of some objects together. Old programs fill areas with thousands of lines
/// that cover each other: of a few neighbours little is left to be joined with the
/// others.
fn joined(run: &[Object]) -> Vec<Polygon> {
    const AT_ONCE: usize = 3000;
    let area = |o: &[Object]| union(&o.iter().flat_map(|o| o.area.iter().cloned()).collect::<Vec<_>>(), &[]);
    let mut parts: Vec<Vec<Polygon>> = run.chunks(AT_ONCE).map(area).collect();
    while parts.len() > 1 {
        parts = parts.chunks(8).map(|p| union(&p.concat(), &[])).collect();
        // A corner that is rounded to the grid leaves a crack beside a side that has none.
        parts.iter_mut().flatten().for_each(|p| p.holes.retain(|h| !is_crack(h)));
    }
    parts.pop().unwrap_or_default()
}

/// Whether a ring encloses nothing that is wider than some steps of the grid.
fn is_crack(ring: &[Point]) -> bool {
    let around: f64 = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| distance(*a, *b)).sum();
    crate::geometry::signed_area(ring).abs() < 1e-5 * around
}

/// Letters with the number behind each.
fn words(block: &str) -> Result<Vec<(char, String)>, String> {
    let mut out: Vec<(char, String)> = Vec::new();
    for c in block.chars() {
        if c.is_ascii_alphabetic() {
            out.push((c.to_ascii_uppercase(), String::new()));
        } else if c.is_ascii_digit() || matches!(c, '+' | '-' | '.') {
            out.last_mut().ok_or_else(|| format!("`{}` is not known", shown(block)))?.1.push(c);
        } else {
            return Err(format!("`{}` is not known", shown(block)));
        }
    }
    Ok(out)
}

fn is_comment(block: &str) -> bool {
    let digits = block.trim_start().strip_prefix('G').map(|r| r.trim_start_matches('0'));
    digits.is_some_and(|d| d.strip_prefix('4').is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_digit())))
}

fn is_neutral(code: &str, rest: &str) -> bool {
    let neutral = if code == "SF" { 1.0 } else { 0.0 };
    match code {
        "IR" => rest.parse() == Ok(0.0),
        _ => words(rest).is_ok_and(|w| w.iter().all(|(_, v)| v.parse() == Ok(neutral))),
    }
}

fn decimal(text: &str) -> Result<f64, String> {
    text.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("`{}` is no number", shown(text)))
}

/// `\u0025` stands for a character that means something in the format.
fn unescaped(text: &str) -> String {
    let mut parts = text.split("\\u");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let hex = part.get(..4).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32);
        match hex {
            Some(c) => out.extend(std::iter::once(if c.is_control() { ' ' } else { c }).chain(part[4..].chars())),
            None => out.extend(["\\u", part]),
        }
    }
    out
}

/// The beginning of a text that may be long or not printable.
fn shown(text: &str) -> String {
    let short: String = text.chars().filter(|c| !c.is_control()).take(30).collect();
    if short.len() < text.len() { format!("{short}...") } else { short }
}
