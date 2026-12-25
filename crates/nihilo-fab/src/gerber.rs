//! Gerber files with attributes, after revision 2026.05 of the format. Numbers in
//! brackets are sections of its specification.
//!
//! Attributes are written as standard comments, `G04 #@! TF.. *`, which mean the same
//! as commands (5.1.1) and which readers that do not know them pass over.

use nihilo_geom::copper::{Origin, pieces};
use nihilo_geom::surface::{Ink, Mark, Opening, openings, paste, printed};
use nihilo_geom::{Point, Shape, area, place, point_segment, union};
use nihilo_ir::*;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::f64::consts::SQRT_2;
use std::fmt::Write;

/// The files that describe a board, by extension: one for each layer of copper, and seven
/// more. Layers inside are called as the factory calls them, the first one `G1`,
/// <https://jlcpcb.com/help/article/Suggested-Naming-Patterns>.
pub fn gerber_files(d: &Design, l: &Layout) -> Vec<(String, String)> {
    let [top, bottom] = Face::ALL;
    let layers = d.board.coppers().map(|layer| {
        let kind = match d.board.face(layer) {
            Some(Face::Top) => "GTL".into(),
            Some(Face::Bottom) => "GBL".into(),
            None => format!("G{}", layer.index()),
        };
        (kind, copper(d, l, layer))
    });
    let others = [
        ("GTS", mask(d, l, top)),
        ("GBS", mask(d, l, bottom)),
        ("GTO", legend(d, l, top)),
        ("GBO", legend(d, l, bottom)),
        ("GTP", stencil(d, l, top)),
        ("GBP", stencil(d, l, bottom)),
        ("GKO", profile(d)),
    ];
    layers.chain(others.map(|(kind, file)| (kind.into(), file))).collect()
}

fn side(layer: Face) -> &'static str {
    match layer {
        Face::Top => "Top",
        Face::Bottom => "Bot",
    }
}

fn copper(d: &Design, l: &Layout, layer: Copper) -> String {
    let mut image = Image::default();
    pours(&mut image, d, l, layer);
    let (pads, rest): (Vec<_>, Vec<_>) = pieces(d, l, layer).into_iter().partition(|p| matches!(p.origin, Origin::Pad(..)));
    for piece in rest {
        image.about(".N", piece.net.map(|n| text(&d.nets[n].name)));
        match piece.origin {
            Origin::Track(i) => image.draw(l.tracks[i].from, l.tracks[i].to, l.tracks[i].width_mm, "Conductor"),
            Origin::Spot(_) => image.flash(&Blank::upright(&piece.shape), "TestPad"),
            _ => image.flash(&Blank::upright(&piece.shape), "ViaPad"),
        }
    }
    // Pads come last, so that nothing else inherits what is said about their pins.
    for piece in pads {
        let Origin::Pad(part, i) = piece.origin else { continue };
        let (def, pad) = (d.def(part), &d.footprint(part).pads[i]);
        let pin = d.pad_pin(part, pad).map(|r| &def.pins[r.pin]);
        let mut name = format!("{},{}", text(&d.parts[part].refdes), text(&pad.num));
        name.extend(pin.map(|pin| format!(",{}", text(&pin.name))));
        image.about(".P", Some(name));
        // Without a net: `N/C` for a pin left open, nothing for a pad that has no
        // part in the circuit (5.6.13).
        let open = if pin.is_some() { "N/C" } else { "" };
        image.about(".N", Some(piece.net.map_or(open.to_string(), |n| text(&d.nets[n].name))));
        let function = match pad.kind {
            _ if def.class == PartClass::TestPoint => "TestPad",
            PadKind::Smd => "SMDPad,CuDef",
            PadKind::Via => "HeatsinkPad",
            PadKind::Tht | PadKind::Npth => "ComponentPad",
        };
        image.flash(&Blank::of(d, l, piece.origin, &piece.shape, |p, pad| p.has_copper(pad, &d.board, layer)), function);
    }
    image.file(d, &format!("Copper,L{},{}", layer.index() + 1, d.board.face(layer).map_or("Inr", side)), Some("Positive"))
}

/// Areas of copper. Each is filled first, then its holes are taken out (4.10.5). What
/// lies inside a hole is smaller than the area around it, so nothing is erased that was
/// meant to stay when large areas come first.
fn pours(image: &mut Image, d: &Design, l: &Layout, layer: Copper) {
    let mut nets: BTreeMap<NetId, Vec<Polygon>> = BTreeMap::new();
    for p in l.pours.iter().filter(|p| p.layer == layer) {
        nets.entry(p.net).or_default().extend(p.polygons.iter().map(directed));
    }
    let mut areas: Vec<(NetId, Area)> = Vec::new();
    for (net, own) in nets {
        // Areas of one net may overlap; then the hole of one would cut the other.
        areas.extend(union(&own, &[]).iter().flat_map(Area::of).map(|a| (net, a)));
    }
    areas.sort_by_cached_key(|(_, a)| Reverse(a.size()));
    for (net, area) in areas {
        image.about(".N", Some(text(&d.nets[net].name)));
        image.body.push_str("G04 #@! TA.AperFunction,Conductor*\n");
        image.region(&area.filled);
        image.body.push_str("G04 #@! TD.AperFunction*\n");
        if !area.holes.is_empty() {
            image.about(".N", None);
            image.body.push_str("%LPC*%\n");
            image.region(&area.holes);
            image.body.push_str("%LPD*%\n");
        }
    }
}

/// The same area with every ring running as the IR wants it. A hole that runs like its
/// outline would silently be filled by [`union`]: a short circuit in the factory.
fn directed(p: &Polygon) -> Polygon {
    let turned = |ring: &Vec<Point>, outline: bool| {
        let mut ring = ring.clone();
        if (area(&[ring.clone().into()]) > 0.0) != outline {
            ring.reverse();
        }
        ring
    };
    Polygon { outer: turned(&p.outer, true), holes: p.holes.iter().map(|h| turned(h, false)).collect() }
}

/// An area as it is painted.
struct Area {
    filled: Vec<Vec<Spot>>,
    holes: Vec<Vec<Spot>>,
}

impl Area {
    /// What hangs on the rim of a hole by one point becomes an area of its own, because
    /// it has to be painted after the hole.
    fn of(p: &Polygon) -> Vec<Area> {
        let copper = |c: &Vec<Spot>| doubled(c) > 0;
        let (filled, mut holes): (Vec<_>, Vec<_>) = contours(&p.outer).into_iter().partition(copper);
        let (islands, more): (Vec<_>, Vec<_>) = p.holes.iter().flat_map(|h| contours(h)).partition(copper);
        holes.extend(more);
        let islands = islands.into_iter().map(|i| Area { filled: vec![i], holes: Vec::new() });
        [Area { filled, holes }].into_iter().chain(islands).filter(|a| !a.filled.is_empty()).collect()
    }

    /// Of what is filled, holes included.
    fn size(&self) -> i128 {
        self.filled.iter().map(|c| doubled(c)).sum()
    }
}

fn mask(d: &Design, l: &Layout, layer: Face) -> String {
    openings_file(d, l, layer, openings(d, l, layer)).file(d, &format!("Soldermask,{}", side(layer)), Some("Negative"))
}

fn stencil(d: &Design, l: &Layout, layer: Face) -> String {
    openings_file(d, l, layer, paste(d, l, layer)).file(d, &format!("Paste,{}", side(layer)), Some("Positive"))
}

fn openings_file(d: &Design, l: &Layout, layer: Face, openings: Vec<Opening>) -> Image {
    let mut image = Image::default();
    for o in openings {
        // The functions of pads are reserved for copper (5.6.10).
        image.flash(&Blank::of(d, l, o.origin, &o.shape, |p, pad| p.pad_faces(pad).contains(&layer)), "Material");
    }
    image
}

fn legend(d: &Design, l: &Layout, layer: Face) -> String {
    let mut image = Image::default();
    for ink in printed(d, l, layer) {
        let part = match ink.mark {
            Mark::Line(part, _) | Mark::Pin1(part) => Some(&d.parts[part].refdes),
            Mark::Text(i) => d.parts.iter().map(|p| &p.refdes).find(|r| **r == l.texts[i].text),
        };
        image.about(".C", part.map(|r| text(r)));
        let Ink { from, to, width_mm, .. } = ink;
        if from == to {
            image.flash(&Blank::upright(&ink.shape()), "Material");
        } else {
            image.draw(from, to, width_mm, "Material");
        }
    }
    image.file(d, &format!("Legend,{}", side(layer)), Some("Positive"))
}

/// One line around the board, whose centre is the edge.
fn profile(d: &Design) -> String {
    let b = &d.board;
    let corner = b.corner_mm.min(b.width_mm / 2.0).min(b.height_mm / 2.0);
    let (w, h, r) = (steps(b.width_mm), steps(b.height_mm), steps(corner));
    let mut image = Image::default();
    image.tool("C,0.15".into(), "Profile");
    image.body.push_str("G75*\n");
    if !b.outline.is_empty() {
        image.ring(&nihilo_geom::edge::ring(b));
        b.cutouts.iter().for_each(|c| image.cutout(c));
        return image.file(d, "Profile,NP", None);
    }
    image.go((r, 0), "D02");
    // To the end of each side, then around the corner. The centre of an arc is
    // counted from where it begins.
    image.line((w - r, 0));
    image.arc((w, r), (0, r));
    image.line((w, h - r));
    image.arc((w - r, h), (-r, 0));
    image.line((r, h));
    image.arc((0, h - r), (0, -r));
    image.line((0, r));
    image.arc((r, 0), (r, 0));
    for c in &b.cutouts {
        image.cutout(c);
    }
    image.file(d, "Profile,NP", None)
}

impl Image {
    /// The outline of a board that is no rectangle.
    fn ring(&mut self, ring: &nihilo_geom::exact::Ring) {
        self.go(round(ring[0].from), "D02");
        for e in ring {
            match e.arc {
                None => self.line(round(e.to)),
                Some((c, ccw)) => {
                    let ((x, y), (mx, my)) = (round(e.from), round(c.centre));
                    self.bow(round(e.to), (mx - x, my - y), ccw);
                }
            }
        }
    }

    /// The line around a piece that is cut out.
    fn cutout(&mut self, c: &Cutout) {
        let ring = place::cutout(c).ring();
        self.go(round(ring[0].from), "D02");
        for bow in &ring {
            match bow.centre {
                None => self.line(round(bow.to)),
                Some(m) => {
                    let ((x, y), (mx, my)) = (round(bow.from), round(m));
                    self.arc(round(bow.to), (mx - x, my - y));
                }
            }
        }
    }
}

/// A rectangle with rounded corners, turned about its centre: what every pad and
/// every opening is.
#[derive(Clone, Copy, Debug)]
struct Blank {
    centre: Point,
    size: (f64, f64),
    corner: f64,
    rot_deg: f64,
}

impl Blank {
    /// A shape that is not turned, or by which angle does not matter.
    fn upright(shape: &Shape) -> Blank {
        let b = shape.bounds();
        let (centre, size) = (((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0), (b.max.0 - b.min.0, b.max.1 - b.min.1));
        Blank { centre, size, corner: 0.0, rot_deg: 0.0 }.rounded_like(shape)
    }

    /// A piece of copper or an opening. Its sides and its angle come from what it
    /// belongs to, all else is measured: how much larger an opening is and how round
    /// its corners are has been decided where the shape was made. `lands` tells whether
    /// the pad itself is there, or only its hole.
    fn of(d: &Design, l: &Layout, origin: Origin, shape: &Shape, lands: impl Fn(&Placement, &Pad) -> bool) -> Blank {
        let upright = Blank::upright(shape);
        if let Origin::Cutout(i) = origin {
            let c = &d.board.cutouts[i];
            let margin = place::cutout(c).bounds().min.0 - shape.bounds().min.0;
            let size = (c.w_mm + 2.0 * margin, c.h_mm + 2.0 * margin);
            return Blank { size, rot_deg: c.rot_deg, ..upright }.rounded_like(shape);
        }
        if let Origin::Window(part, i) = origin {
            let area = &d.footprint(part).windows[i].area;
            let rot_deg = l.placement(part).map_or(0.0, |p| p.rot_deg);
            return Blank { size: (area.width(), area.height()), rot_deg, ..upright };
        }
        let Origin::Pad(part, i) = origin else { return upright };
        let (Some(p), pad) = (l.placement(part), &d.footprint(part).pads[i]) else { return upright };
        let own = match place::hole(p, pad) {
            Some(hole) if !lands(p, pad) => (pad.drill.unwrap_or_default(), hole),
            _ => ((pad.w, pad.h), place::pad(p, pad)),
        };
        let margin = own.1.bounds().min.0 - shape.bounds().min.0;
        let size = (own.0.0 + 2.0 * margin, own.0.1 + 2.0 * margin);
        Blank { size, rot_deg: p.rot_deg, ..upright }.rounded_like(shape)
    }

    fn rounded_like(self, shape: &Shape) -> Blank {
        let tip = self.at((self.size.0 / 2.0, self.size.1 / 2.0));
        Blank { corner: shape.distance_to(tip) / (SQRT_2 - 1.0), ..self }
    }

    fn at(&self, (x, y): Point) -> Point {
        let (s, c) = sin_cos_deg(self.rot_deg);
        (self.centre.0 + c * x - s * y, self.centre.1 + s * x + c * y)
    }

    /// The aperture that prints it: a standard one if there is one, else the body of
    /// a macro. Macros contain numbers only, no variables: every reader copes with
    /// those.
    fn aperture(&self) -> String {
        let same = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let (w, h) = self.size;
        let half_round = same(self.corner, w.min(h) / 2.0);
        if half_round && same(w, h) {
            return format!("C,{}", number(w));
        }
        if half_round || same(self.corner, 0.0) {
            let form = if half_round { "O" } else { "R" };
            if self.rot_deg.rem_euclid(180.0) == 0.0 {
                return format!("{form},{}X{}", number(w), number(h));
            }
            if self.rot_deg.rem_euclid(180.0) == 90.0 {
                return format!("{form},{}X{}", number(h), number(w));
            }
        }
        // Two crossing rectangles (primitive 21) and a disc (1) in every corner.
        let (x, y) = (w / 2.0 - self.corner, h / 2.0 - self.corner);
        let mut out = Vec::new();
        for (w, h) in [(w, 2.0 * y), (2.0 * x, h)] {
            let bar = format!("21,1,{},{},0,0,{}*", number(w), number(h), number(self.rot_deg));
            if !same(w, 0.0) && !same(h, 0.0) && !out.contains(&bar) {
                out.push(bar);
            }
        }
        for corner in [(x, y), (-x, y), (-x, -y), (x, -y)] {
            let p = Blank { centre: (0.0, 0.0), ..*self }.at(corner);
            let disc = format!("1,1,{},{},{}*", number(2.0 * self.corner), number(p.0), number(p.1));
            if !same(self.corner, 0.0) && !out.contains(&disc) {
                out.push(disc);
            }
        }
        out.join("\n")
    }
}

/// A file in the making: objects, and the apertures they have needed so far.
#[derive(Default)]
struct Image {
    /// Definition and function; the number is the index plus [`FIRST_TOOL`].
    tools: Vec<(String, &'static str)>,
    body: String,
    /// What is in force at the end of `body`: aperture, position, attributes.
    tool: Option<usize>,
    at: Option<Spot>,
    about: BTreeMap<&'static str, String>,
}

const FIRST_TOOL: usize = 10;

impl Image {
    /// Says something about the objects that follow, or takes it back.
    fn about(&mut self, attribute: &'static str, value: Option<String>) {
        if self.about.get(attribute) == value.as_ref() {
            return;
        }
        let _ = match &value {
            Some(v) => writeln!(self.body, "G04 #@! TO{attribute},{v}*"),
            None => writeln!(self.body, "G04 #@! TD{attribute}*"),
        };
        match value {
            Some(v) => self.about.insert(attribute, v),
            None => self.about.remove(attribute),
        };
    }

    fn tool(&mut self, definition: String, function: &'static str) {
        let tool = (definition, function);
        let known = self.tools.iter().position(|t| *t == tool);
        let index = known.unwrap_or(self.tools.len());
        if known.is_none() {
            self.tools.push(tool);
        }
        if self.tool != Some(index) {
            self.tool = Some(index);
            let _ = writeln!(self.body, "D{}*", FIRST_TOOL + index);
        }
    }

    fn go(&mut self, to: Spot, operation: &str) {
        let _ = writeln!(self.body, "X{}Y{}{operation}*", to.0, to.1);
        self.at = Some(to);
    }

    fn flash(&mut self, b: &Blank, function: &'static str) {
        self.tool(b.aperture(), function);
        self.go(grid(b.centre), "D03");
        // Where a flash leaves the pen is clear, but readers have got it wrong.
        self.at = None;
    }

    fn draw(&mut self, from: Point, to: Point, width_mm: f64, function: &'static str) {
        self.tool(format!("C,{}", number(width_mm)), function);
        if self.at != Some(grid(from)) {
            self.go(grid(from), "D02");
        }
        self.go(grid(to), "D01");
    }

    /// Goes on in a straight line, unless it is there already.
    fn line(&mut self, to: Spot) {
        if self.at != Some(to) {
            self.go(to, "D01");
        }
    }

    /// Goes on counter-clockwise around a centre that is given from here.
    fn arc(&mut self, to: Spot, centre: (i64, i64)) {
        self.bow(to, centre, true);
    }

    fn bow(&mut self, to: Spot, centre: (i64, i64), counter_clockwise: bool) {
        // Below 2 um an arc could be read as a full circle (4.7.2).
        if centre.0.abs() + centre.1.abs() < 2_000 {
            return self.line(to);
        }
        let way = if counter_clockwise { "G03" } else { "G02" };
        let _ = writeln!(self.body, "{way}*\nX{}Y{}I{}J{}D01*\nG01*", to.0, to.1, centre.0, centre.1);
        self.at = Some(to);
    }

    fn region(&mut self, contours: &[Vec<Spot>]) {
        self.body.push_str("G36*\n");
        for c in contours {
            self.go(c[0], "D02");
            c[1..].iter().chain([&c[0]]).for_each(|p| self.go(*p, "D01"));
        }
        self.body.push_str("G37*\n");
        self.at = None;
    }

    fn file(mut self, d: &Design, function: &str, polarity: Option<&str>) -> String {
        if self.tools.is_empty() {
            // An image with nothing in it still has an aperture: by that, readers tell
            // it from RS-274-D, which factories refuse.
            self.tools.push(("C,0.1".into(), "Material"));
        }
        let mut out = format!("G04 {} {}*\n", text(&d.name), text(&d.version));
        let _ = writeln!(out, "G04 #@! TF.GenerationSoftware,Nihilo,nihilo-fab,{}*", env!("CARGO_PKG_VERSION"));
        let _ = writeln!(out, "G04 #@! TF.Part,Single*\nG04 #@! TF.SameCoordinates*\nG04 #@! TF.FileFunction,{function}*");
        if let Some(p) = polarity {
            let _ = writeln!(out, "G04 #@! TF.FilePolarity,{p}*");
        }
        out.push_str("%FSLAX46Y46*%\n%MOMM*%\n");
        let mut last = "";
        for (i, (definition, function)) in self.tools.iter().enumerate() {
            let n = FIRST_TOOL + i;
            if last != *function {
                let _ = writeln!(out, "G04 #@! TA.AperFunction,{function}*");
                last = function;
            }
            // The names of standard apertures are letters, macros consist of numbers.
            let _ = match definition.starts_with(|c: char| c.is_ascii_digit()) {
                true => writeln!(out, "%AMPad{n}*\n{definition}%\n%ADD{n}Pad{n}*%"),
                false => writeln!(out, "%ADD{n}{definition}*%"),
            };
        }
        out.push_str("G04 #@! TD*\n%LPD*%\nG01*\n");
        out.push_str(&self.body);
        out.push_str("M02*\n");
        out
    }
}

/// A place in the format 4.6: millionths of a millimetre.
type Spot = (i64, i64);

fn grid(p: Point) -> Spot {
    (steps(p.0), steps(p.1))
}

fn steps(mm: f64) -> i64 {
    (mm * 1e6).round() as i64
}

fn round((x, y): Point) -> Spot {
    (steps(x), steps(y))
}

/// Corners and sides of a contour that do not coincide have to be 1 um apart: programs
/// may move each of them by half of that (4.14.2).
const APART: i64 = 1_000;

/// A ring as contours that keep this distance. Where a corner comes closer to a side,
/// the side is led through the corner, and the ring falls apart there: a contour that
/// meets itself has no specified meaning (4.10.3).
fn contours(ring: &[Point]) -> Vec<Vec<Spot>> {
    let mut out = Vec::new();
    let mut todo: Vec<Vec<Spot>> = vec![ring.iter().map(|p| grid(*p)).collect()];
    while let Some(mut ring) = todo.pop() {
        // Points close to the one before are contacts, too, but quicker to find here.
        ring.dedup_by(|p, last| (p.0 - last.0).pow(2) + (p.1 - last.1).pow(2) < APART * APART);
        if ring.len() < 3 {
            continue;
        }
        let Some((corner, side)) = contact(&ring) else {
            out.push(ring);
            continue;
        };
        // From the corner to where the side begins, and from its end back to the corner.
        let side = (side + ring.len() - corner) % ring.len();
        ring.rotate_left(corner);
        let mut back = ring.split_off(side + 1);
        back.push(ring[0]);
        todo.extend([back, ring]);
    }
    out
}

/// A corner that is too close to a side it does not belong to, and this side.
fn contact(ring: &[Spot]) -> Option<(usize, usize)> {
    let mut by_x: Vec<usize> = (0..ring.len()).collect();
    by_x.sort_by_key(|i| ring[*i]);
    let place = |i: usize| (ring[i].0 as f64, ring[i].1 as f64);
    (0..ring.len()).find_map(|side| {
        let end = (side + 1) % ring.len();
        let (low, high) = (ring[side].0.min(ring[end].0) - APART, ring[side].0.max(ring[end].0) + APART);
        let first = by_x.partition_point(|i| ring[*i].0 < low);
        let mut near = by_x[first..].iter().copied().take_while(|i| ring[*i].0 <= high);
        let corner = near.find(|c| *c != side && *c != end && point_segment(place(*c), place(side), place(end)) < APART as f64)?;
        Some((corner, side))
    })
}

/// Twice the area of a contour, positive if it runs counter-clockwise.
fn doubled(contour: &[Spot]) -> i128 {
    let next = contour.iter().cycle().skip(1);
    contour.iter().zip(next).map(|(a, b)| i128::from(a.0) * i128::from(b.1) - i128::from(b.0) * i128::from(a.1)).sum()
}

/// Millimetres or degrees as a decimal without superfluous digits.
pub fn number(v: f64) -> String {
    let digits = format!("{v:.6}");
    let digits = digits.trim_end_matches('0').trim_end_matches('.');
    if digits == "-0" { "0".into() } else { digits.into() }
}

/// A field of an attribute, or a comment: plain ASCII, everything else escaped
/// (3.4.3).
pub fn text(s: &str) -> String {
    s.chars().fold(String::new(), |mut out, c| {
        let _ = match c {
            ' '..='~' if !"%*,\\".contains(c) => write!(out, "{c}"),
            '\0'..='\u{ffff}' => write!(out, "\\u{:04X}", c as u32),
            _ => write!(out, "\\U{:08X}", c as u32),
        };
        out
    })
}
