//! Bodies of parts, made to be recognised: from the box, the pads and the
//! openings that a package gives, and from what kind of part it is. In the frame
//! of the footprint: millimetres, z up from the surface the part stands on.

use nihilo_geom::font;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_mech::Mesh;
use std::f64::consts::{FRAC_PI_2, TAU};

pub type Point3 = [f64; 3];
type Point = (f64, f64);

/// A surface: its colour and how it reflects.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Stuff {
    pub rgb: [u8; 3],
    pub metal: f32,
    pub rough: f32,
    /// Shines when the part does.
    pub glows: bool,
}

/// Every surface in use, once.
#[derive(Default)]
pub struct Palette(pub Vec<Stuff>);

const TIN: Stuff = Stuff { rgb: [205, 207, 212], metal: 1.0, rough: 0.34, glows: false };
const GOLD: Stuff = Stuff { rgb: [238, 200, 110], metal: 1.0, rough: 0.28, glows: false };
const STEEL: Stuff = Stuff { rgb: [190, 194, 200], metal: 1.0, rough: 0.3, glows: false };
const GLASS: Stuff = Stuff { rgb: [9, 10, 14], metal: 0.0, rough: 0.08, glows: false };
const BLACK: Stuff = Stuff { rgb: [24, 24, 27], metal: 0.0, rough: 0.55, glows: false };
const CERAMIC: Stuff = Stuff { rgb: [226, 224, 216], metal: 0.0, rough: 0.6, glows: false };
/// Print of a laser on a chip.
const PRINT: Stuff = Stuff { rgb: [150, 152, 156], metal: 0.0, rough: 0.8, glows: false };

impl Palette {
    pub fn add(&mut self, s: Stuff) -> u8 {
        let i = self.0.iter().position(|x| *x == s).unwrap_or_else(|| {
            self.0.push(s);
            self.0.len() - 1
        });
        // More kinds of surface than any device has are all like the last one.
        i.min(255) as u8
    }

    pub fn plastic(&mut self, colour: &str) -> u8 {
        self.add(Stuff { rgb: rgb(colour).unwrap_or([60, 62, 66]), metal: 0.0, rough: 0.5, glows: false })
    }
}

pub fn rgb(colour: &str) -> Option<[u8; 3]> {
    Rgb::parse(colour).map(|c| c.0)
}

/// Triangles and the surface of each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub points: Vec<[f32; 3]>,
    pub faces: Vec<([u32; 3], u8)>,
}

impl Shape {
    pub fn mesh(&mut self, m: &Mesh, stuff: u8) {
        let first = self.points.len() as u32;
        self.points.extend(&m.vertices);
        self.faces.extend(m.triangles.iter().map(|t| (t.map(|i| i + first), stuff)));
    }

    /// The skin around cross-sections of equally many points each, closed by the
    /// first and the last, which are convex. Upwards, where they turn
    /// counter-clockwise seen from above.
    fn loft(&mut self, rings: &[Vec<Point3>], stuff: u8) {
        self.tube(rings, stuff);
        let ends = [rings.first().map(|r| (r, true)), rings.last().map(|r| (r, false))];
        for (ring, first) in ends.into_iter().flatten() {
            self.lid(ring, first, stuff);
        }
    }

    fn tube(&mut self, rings: &[Vec<Point3>], stuff: u8) {
        for pair in rings.windows(2) {
            let n = pair[0].len() as u32;
            let first = self.push(pair.iter().flatten());
            for i in 0..n {
                let (a, b) = (first + i, first + (i + 1) % n);
                self.faces.push(([a, b, b + n], stuff));
                self.faces.push(([a, b + n, a + n], stuff));
            }
        }
    }

    fn lid(&mut self, ring: &[Point3], turned: bool, stuff: u8) {
        let first = self.push(ring);
        for i in 1..ring.len() as u32 - 1 {
            let (a, b) = if turned { (i + 1, i) } else { (i, i + 1) };
            self.faces.push(([first, first + a, first + b], stuff));
        }
    }

    fn push<'a>(&mut self, points: impl IntoIterator<Item = &'a Point3>) -> u32 {
        let first = self.points.len() as u32;
        self.points.extend(points.into_iter().map(|p| p.map(|v| v as f32)));
        first
    }

    /// An upright box, its upper edges taken off by `bevel`.
    fn block(&mut self, r: RectMm, z: Point, bevel: f64, stuff: u8) {
        let bevel = bevel.min(r.width() / 3.0).min(r.height() / 3.0).min((z.1 - z.0) / 2.0).max(0.0);
        let ring = |inset: f64, z: f64| rounded(inside(r, inset), 0.0, z);
        let rings =
            if bevel > 0.0 { vec![ring(0.0, z.0), ring(0.0, z.1 - bevel), ring(bevel, z.1)] } else { vec![ring(0.0, z.0), ring(0.0, z.1)] };
        self.loft(&rings, stuff);
    }

    fn disc(&mut self, c: Point, radius: f64, z: Point, bevel: f64, stuff: u8) {
        let ring = |r: f64, z: f64| circle(c, r, z);
        let rings = if bevel > 0.0 {
            vec![ring(radius, z.0), ring(radius, z.1 - bevel), ring(radius - bevel, z.1)]
        } else {
            vec![ring(radius, z.0), ring(radius, z.1)]
        };
        self.loft(&rings, stuff);
    }

    /// Moulded plastic: widest at half its height, so that it leaves its mould.
    fn moulded(&mut self, r: RectMm, z: Point, stuff: u8) {
        let lean = 0.12 * (z.1 - z.0) / 2.0;
        let middle = (z.0 + z.1) / 2.0;
        let rim = 0.06 * (z.1 - z.0);
        let ring = |inset: f64, z: f64| rounded(inside(r, inset), 0.0, z);
        self.loft(&[ring(lean, z.0), ring(0.0, middle), ring(lean, z.1 - rim), ring(lean + rim, z.1)], stuff);
    }

    /// A strip of metal of constant width along a line in the plane that `out`
    /// and the vertical span.
    fn strip(&mut self, from: Point, out: Point, width: f64, thick: f64, line: &[Point], stuff: u8) {
        let across = (-out.1, out.0);
        let rings: Vec<Vec<Point3>> = (0..line.len())
            .map(|i| {
                let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
                let l = (b.0 - a.0).hypot_(b.1 - a.1).max(1e-9);
                let (nu, nz) = (-(b.1 - a.1) / l * thick / 2.0, (b.0 - a.0) / l * thick / 2.0);
                let at = |side: f64, up: f64| {
                    let (u, z) = (line[i].0 + up * nu, line[i].1 + up * nz);
                    let s = side * width / 2.0;
                    [from.0 + u * out.0 + s * across.0, from.1 + u * out.1 + s * across.1, z]
                };
                vec![at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)]
            })
            .collect();
        self.loft(&rings, stuff);
    }

    /// Letters as thin strokes just above a surface.
    fn print(&mut self, text: &str, c: Point, height: f64, turned: bool, z: f64, stuff: u8) {
        let half = 0.07 * height;
        let place = |p: Point| {
            let (x, y) = (p.0 * height, p.1 * height);
            if turned { (c.0 - y, c.1 + x) } else { (c.0 + x, c.1 + y) }
        };
        for line in font::strokes(text) {
            for w in line.windows(2) {
                let (a, b) = (place(w[0]), place(w[1]));
                let l = (b.0 - a.0).hypot_(b.1 - a.1);
                if l < 1e-9 {
                    continue;
                }
                let along = ((b.0 - a.0) / l * half, (b.1 - a.1) / l * half);
                let corner = |p: Point, u: f64, v: f64| [p.0 + u * along.0 - v * along.1, p.1 + u * along.1 + v * along.0, z];
                self.lid(&[corner(a, -1.0, -1.0), corner(b, 1.0, -1.0), corner(b, 1.0, 1.0), corner(a, -1.0, 1.0)], false, stuff);
            }
        }
    }

    /// Everything so far, built along x around the origin, turned to lie along
    /// `axis` around `centre`.
    fn laid(mut self, centre: Point, axis: Point) -> Shape {
        for p in &mut self.points {
            let (x, y) = (f64::from(p[0]), f64::from(p[1]));
            p[0] = (centre.0 + x * axis.0 - y * axis.1) as f32;
            p[1] = (centre.1 + x * axis.1 + y * axis.0) as f32;
        }
        self
    }
}

fn inside(r: RectMm, inset: f64) -> RectMm {
    RectMm { x0: r.x0 + inset, y0: r.y0 + inset, x1: r.x1 - inset, y1: r.y1 - inset }
}

fn centred(length: f64, width: f64) -> RectMm {
    RectMm::centered(length, width)
}

/// Counter-clockwise, seen from above.
fn rounded(r: RectMm, corner: f64, z: f64) -> Vec<Point3> {
    if corner <= 0.0 {
        return vec![[r.x0, r.y0, z], [r.x1, r.y0, z], [r.x1, r.y1, z], [r.x0, r.y1, z]];
    }
    const STEPS: u32 = 5;
    let centres = [(r.x1, r.y0, 1.0, -1.0), (r.x1, r.y1, 1.0, 1.0), (r.x0, r.y1, -1.0, 1.0), (r.x0, r.y0, -1.0, -1.0)];
    let arc = |(i, (x, y, sx, sy)): (usize, (f64, f64, f64, f64))| {
        (0..=STEPS).map(move |k| {
            let (s, c) = (FRAC_PI_2 * (i as f64 - 1.0 + f64::from(k) / f64::from(STEPS))).sin_cos_();
            [x - sx * corner + corner * c, y - sy * corner + corner * s, z]
        })
    };
    centres.into_iter().enumerate().flat_map(arc).collect()
}

fn circle(c: Point, radius: f64, z: f64) -> Vec<Point3> {
    let sides = if radius < 0.6 { 14 } else { 28 };
    (0..sides)
        .map(|i| {
            let (s, k) = (TAU * f64::from(i) / f64::from(sides)).sin_cos_();
            [c.0 + radius * k, c.1 + radius * s, z]
        })
        .collect()
}

/// Everything one shape is made from.
struct Subject<'a> {
    def: &'a PartDef,
    fp: &'a Footprint,
    body: &'a Body,
    /// The body in plan.
    plan: RectMm,
    centre: Point,
    low: f64,
    top: f64,
    /// Thickness of the board that leads go through.
    board: f64,
}

pub fn shape(d: &Design, part: PartId, stuffs: &mut Palette) -> Shape {
    let (def, fp, body) = (d.def(part), d.footprint(part), d.body(part));
    let (cx, cy, low) = body.offset_mm;
    let half = (body.size_mm.0 / 2.0, body.size_mm.1 / 2.0);
    let s = Subject {
        def,
        fp,
        body,
        plan: RectMm { x0: cx - half.0, y0: cy - half.1, x1: cx + half.0, y1: cy + half.1 },
        centre: (cx, cy),
        low,
        top: body.top_mm(),
        board: d.board.thickness_mm,
    };
    let has = |kind| body.openings.iter().any(|o| o.kind == kind);
    let two = fp.pads.len() == 2 && fp.pads.iter().all(|p| p.kind == PadKind::Smd);
    // A shell of metal stands with tabs in the board, beside contacts that lie flat on it.
    let shell = [PadKind::Smd, PadKind::Tht].iter().all(|kind| fp.pads.iter().any(|p| p.kind == *kind));
    if d.is_flat(part) {
        // Holes are drawn with the board.
        return if def.takes_wires() { Shape::default() } else { s.bare(stuffs) };
    }
    match def.class {
        PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor | PartClass::Fuse if two => s.chip(stuffs),
        PartClass::Led if two => s.light(&d.parts[part], stuffs),
        PartClass::Led if fp.pads.iter().all(|p| p.kind == PadKind::Smd) => s.lamp(stuffs),
        _ if has(OpeningKind::Plug) && shell => s.socket(stuffs),
        _ if has(OpeningKind::Plug) => s.housing(stuffs),
        PartClass::Connector if fp.pads.iter().any(|p| p.kind == PadKind::Tht) => s.header(stuffs),
        PartClass::Switch if has(OpeningKind::Button) => s.button(stuffs),
        _ if has(OpeningKind::Shaft) => s.knob(stuffs),
        PartClass::Display => s.display(stuffs),
        _ => s.package(stuffs),
    }
}

impl Subject<'_> {
    fn pads(&self, kind: PadKind) -> impl Iterator<Item = &Pad> {
        self.fp.pads.iter().filter(move |p| p.kind == kind)
    }

    /// Only copper: a test point.
    fn bare(&self, stuffs: &mut Palette) -> Shape {
        let tin = stuffs.add(TIN);
        let mut s = Shape::default();
        for p in self.pads(PadKind::Smd) {
            let radius = p.w.min(p.h) / 2.0;
            match p.shape {
                PadShape::Circle => s.disc((p.x, p.y), radius, (0.0, 0.03), 0.01, tin),
                _ => s.block(
                    RectMm { x0: p.x - p.w / 2.0, y0: p.y - p.h / 2.0, x1: p.x + p.w / 2.0, y1: p.y + p.h / 2.0 },
                    (0.0, 0.03),
                    0.01,
                    tin,
                ),
            }
        }
        self.through(&mut s, 0.03, stuffs);
        s
    }

    /// From the first pad to the second, and the size of the body along and
    /// across that direction.
    fn axis(&self) -> (Point, f64, f64) {
        let (a, b) = (&self.fp.pads[0], &self.fp.pads[1]);
        let (w, h) = (self.body.size_mm.0, self.body.size_mm.1);
        if (b.x - a.x).abs() >= (b.y - a.y).abs() { (((b.x - a.x).signum(), 0.0), w, h) } else { ((0.0, (b.y - a.y).signum()), h, w) }
    }

    /// A ceramic block between two metal ends.
    fn chip(&self, stuffs: &mut Palette) -> Shape {
        let (axis, length, width) = self.axis();
        let (z0, z1) = (self.low, self.top);
        let height = z1 - z0;
        let (tin, own) = (stuffs.add(TIN), stuffs.plastic(&self.body.color));
        let cap = (0.2 * length).clamp(0.12, 0.7);
        let inner = length / 2.0 - cap;
        let mut s = Shape::default();
        for side in [-1.0, 1.0] {
            let (a, b) = (side * length / 2.0, side * inner);
            let r = RectMm { x0: a.min(b), y0: -width / 2.0, x1: a.max(b), y1: width / 2.0 };
            s.block(r, (z0, z1), 0.08 * height, tin);
        }
        let overlap = 0.1 * cap;
        let core = centred(2.0 * (inner + overlap), 0.97 * width);
        if self.def.class == PartClass::Resistor {
            // The resistive film lies on top of white ceramic.
            let white = stuffs.add(CERAMIC);
            s.block(core, (z0 + 0.03 * height, z1 - 0.12 * height), 0.0, white);
            s.block(centred(2.0 * (inner + overlap), 0.86 * width), (z1 - 0.12 * height, z1 - 0.02 * height), 0.03 * height, own);
        } else {
            s.block(core, (z0 + 0.03 * height, z1 - 0.03 * height), 0.05 * height, own);
        }
        s.laid(self.centre, axis)
    }

    /// A light with two ends: a carrier with the lens on it.
    fn light(&self, part: &Part, stuffs: &mut Palette) -> Shape {
        let (axis, length, width) = self.axis();
        let (z0, z1) = (self.low, self.top);
        let shelf = z0 + 0.38 * (z1 - z0);
        let (tin, white) = (stuffs.add(TIN), stuffs.add(CERAMIC));
        let tint = part.options.get("color").and_then(|c| named(c)).or(rgb(&self.body.color)).unwrap_or([232, 244, 216]);
        // A light that is off shows little of its colour.
        let pale = tint.map(|v| (0.45 * f32::from(v) + 0.5 * 235.0) as u8);
        let lens = stuffs.add(Stuff { rgb: pale, metal: 0.0, rough: 0.18, glows: true });
        let cap = 0.18 * length;
        let mut s = Shape::default();
        s.block(centred(length - 2.0 * cap, width), (z0, shelf), 0.0, white);
        for side in [-1.0, 1.0] {
            let (a, b) = (side * length / 2.0, side * (length / 2.0 - cap));
            s.block(RectMm { x0: a.min(b), y0: -width / 2.0, x1: a.max(b), y1: width / 2.0 }, (z0, shelf), 0.0, tin);
        }
        s.block(centred(length - 2.0 * cap, 0.94 * width), (shelf, z1), 0.3 * (z1 - shelf), lens);
        s.laid(self.centre, axis)
    }

    /// A light with a chip inside: a white frame around a round window.
    fn lamp(&self, stuffs: &mut Palette) -> Shape {
        let frame = stuffs.plastic(&self.body.color);
        let lens = stuffs.add(Stuff { rgb: [236, 232, 205], metal: 0.0, rough: 0.2, glows: true });
        let mut s = Shape::default();
        s.block(self.plan, (self.low, self.top), 0.04, frame);
        let radius = 0.4 * self.body.size_mm.0.min(self.body.size_mm.1);
        s.disc(self.centre, radius, (self.top - 0.1, self.top + 0.01), 0.0, lens);
        self.legs(&mut s, stuffs);
        self.first_pin(&mut s, stuffs);
        s
    }

    /// Black plastic, legs or contacts below it, a dot at pin 1, its name on top.
    fn package(&self, stuffs: &mut Palette) -> Shape {
        let own = stuffs.plastic(&self.body.color);
        let mut s = Shape::default();
        let (w, h, _) = self.body.size_mm;
        let stands = self.pads(PadKind::Smd).any(|p| self.leaves(p).is_some());
        let foot = if stands && self.low == 0.0 { 0.06 * self.top } else { self.low };
        self.legs(&mut s, stuffs);
        self.through(&mut s, foot + 0.2, stuffs);
        s.moulded(self.plan, (foot, self.top), own);
        match self.def.class {
            // Kept small: the hole in the middle is what one knows it by.
            PartClass::Sounder => {
                let dark = stuffs.add(BLACK);
                s.disc(self.centre, 0.12 * w.min(h), (self.top - 0.2, self.top + 0.012), 0.0, dark);
                let ring = stuffs.add(PRINT);
                s.disc(self.centre, 0.14 * w.min(h), (self.top - 0.2, self.top + 0.006), 0.0, ring);
            }
            PartClass::Sensor if self.body.openings.iter().any(|o| o.kind == OpeningKind::Vent) => {
                let ring = stuffs.add(PRINT);
                let dark = stuffs.add(BLACK);
                s.disc(self.centre, 0.3 * w.min(h), (self.top - 0.1, self.top + 0.004), 0.0, ring);
                s.disc(self.centre, 0.25 * w.min(h), (self.top - 0.1, self.top + 0.008), 0.0, dark);
            }
            PartClass::Diode => self.cathode(&mut s, stuffs),
            _ => {
                self.first_pin(&mut s, stuffs);
                self.name(&mut s, stuffs);
            }
        }
        s
    }

    /// A stripe at the end next to the mark on the board.
    fn cathode(&self, s: &mut Shape, stuffs: &mut Palette) {
        let Some(mark) = self.fp.pin1_mark else { return };
        let print = stuffs.add(PRINT);
        let (r, z) = (inside(self.plan, 0.08 * self.top), (self.top, self.top + 0.006));
        let (dx, dy) = (mark.0 - self.centre.0, mark.1 - self.centre.1);
        let stripe = if dx.abs() >= dy.abs() {
            let (at, deep) = (if dx < 0.0 { r.x0 + 0.1 * r.width() } else { r.x1 - 0.28 * r.width() }, 0.18 * r.width());
            RectMm { x0: at, x1: at + deep, ..r }
        } else {
            let (at, deep) = (if dy < 0.0 { r.y0 + 0.1 * r.height() } else { r.y1 - 0.28 * r.height() }, 0.18 * r.height());
            RectMm { y0: at, y1: at + deep, ..r }
        };
        s.block(stripe, z, 0.0, print);
    }

    fn first_pin(&self, s: &mut Shape, stuffs: &mut Palette) {
        let Some(mark) = self.fp.pin1_mark else { return };
        let small = self.body.size_mm.0.min(self.body.size_mm.1);
        if small < 1.2 {
            return;
        }
        let r = inside(self.plan, 0.2 * small);
        let at = (mark.0.clamp(r.x0, r.x1), mark.1.clamp(r.y0, r.y1));
        let print = stuffs.add(PRINT);
        s.disc(at, (0.05 * small).clamp(0.08, 0.4), (self.top - 0.01, self.top + 0.005), 0.0, print);
    }

    /// The type, along the longer side, where there is room to read it.
    fn name(&self, s: &mut Shape, stuffs: &mut Palette) {
        let (w, h, _) = self.body.size_mm;
        let (long, short) = (w.max(h), w.min(h));
        let text = self.def.name.to_uppercase();
        let height = (0.24 * short).min(0.8 * long / font::width(&text).max(0.1)).min(2.0);
        if !text.is_ascii() || height < 0.35 {
            return;
        }
        let print = stuffs.add(PRINT);
        s.print(&text, self.centre, height, h > w, self.top + 0.004, print);
    }

    /// The direction in which a pad lies outside of the body, and how far out.
    fn leaves(&self, p: &Pad) -> Option<Point> {
        let (dx, dy) = (p.x - self.centre.0, p.y - self.centre.1);
        let out = (dx.abs() - self.plan.width() / 2.0, dy.abs() - self.plan.height() / 2.0);
        if out.0.max(out.1) <= 0.0 {
            None
        } else if out.0 >= out.1 {
            Some((dx.signum(), 0.0))
        } else {
            Some((0.0, dy.signum()))
        }
    }

    /// From every pad to the body: legs where the pad lies beside it, contacts
    /// where it lies below.
    fn legs(&self, s: &mut Shape, stuffs: &mut Palette) {
        let tin = stuffs.add(TIN);
        let thick = (0.13 * (self.top - self.low)).clamp(0.1, 0.25);
        for p in self.pads(PadKind::Smd) {
            let Some(out) = self.leaves(p) else {
                let edge = inside(self.plan, -0.02);
                let r = RectMm {
                    x0: (p.x - p.w / 2.0).max(edge.x0),
                    y0: (p.y - p.h / 2.0).max(edge.y0),
                    x1: (p.x + p.w / 2.0).min(edge.x1),
                    y1: (p.y + p.h / 2.0).min(edge.y1),
                };
                if r.width() > 0.0 && r.height() > 0.0 {
                    s.block(r, (0.0, self.low + 0.2 * (self.top - self.low).min(1.0)), 0.0, tin);
                }
                continue;
            };
            let (reach, across, wide) =
                if out.0 != 0.0 { ((p.x - self.centre.0).abs(), p.w, p.h) } else { ((p.y - self.centre.1).abs(), p.h, p.w) };
            let from = if out.0 != 0.0 { (self.centre.0, p.y) } else { (p.x, self.centre.1) };
            let side = if out.0 != 0.0 { self.plan.width() / 2.0 } else { self.plan.height() / 2.0 };
            let tip = reach + 0.36 * across;
            let heel = (tip - side) * 0.45;
            let shoulder = self.low + 0.45 * (self.top - self.low);
            let line = [
                (side - 0.1, shoulder),
                (side + 0.3 * heel, shoulder),
                (side + 0.55 * heel, shoulder - 0.1 * (shoulder - thick)),
                (side + 0.85 * heel, 0.2 * shoulder + thick / 2.0),
                (side + 1.1 * heel, thick / 2.0),
                (tip, thick / 2.0),
            ];
            s.strip(from, out, 0.72 * wide, thick, &line, tin);
        }
    }

    /// Leads through the board up to `top`, with the solder on the far side.
    fn through(&self, s: &mut Shape, top: f64, stuffs: &mut Palette) {
        let tin = stuffs.add(TIN);
        for p in self.pads(PadKind::Tht) {
            let hole = p.drill.unwrap_or((p.w / 2.0, p.h / 2.0));
            let lead = 0.62 * hole.0.min(hole.1);
            self.pin(p, lead, top, tin, s);
            self.joint(p, lead, s, tin);
        }
    }

    /// A lead in the hole of a pad, a flat one in a slot. It ends at `top` below the body or in
    /// it; beside the body it goes up to half the height of that and from there into its side.
    fn pin(&self, p: &Pad, thick: f64, top: f64, stuff: u8, s: &mut Shape) {
        let hole = p.drill.unwrap_or((p.w / 2.0, p.h / 2.0));
        let short = hole.0.min(hole.1);
        let size = (thick + hole.0 - short, thick + hole.1 - short);
        let end = -self.body.leads_mm.max(0.2);
        let tip = 0.3 * thick;
        let around = RectMm { x0: p.x - size.0 / 2.0, y0: p.y - size.1 / 2.0, x1: p.x + size.0 / 2.0, y1: p.y + size.1 / 2.0 };
        let ring = |less: f64, z: f64| rounded(inside(around, less), 0.0, z);
        let mut rings = vec![ring(0.2 * thick, end), ring(0.0, end + tip)];
        let height = self.body.size_mm.2;
        let to = (p.x.clamp(self.plan.x0, self.plan.x1), p.y.clamp(self.plan.y0, self.plan.y1));
        let (dx, dy) = (to.0 - p.x, to.1 - p.y);
        let gap = dx.hypot_(dy);
        if height <= 0.0 || gap <= 0.0 {
            rings.extend([ring(0.0, top - tip), ring(0.2 * thick, top)]);
            return s.loft(&rings, stuff);
        }
        let middle = self.low + height / 2.0;
        let half = 0.5 * thick.min(0.8 * height);
        rings.push(ring(0.0, middle + half));
        s.loft(&rings, stuff);
        let out = (dx / gap, dy / gap);
        // A corner is reached aslant, where neither side of a flat lead lies across.
        let (deep, wide) = match (dx == 0.0, dy == 0.0) {
            (_, true) => size,
            (true, _) => (size.1, size.0),
            _ => (thick, thick),
        };
        let into = 0.25 * self.plan.width().min(self.plan.height());
        s.strip((p.x, p.y), out, wide, 2.0 * half, &[(-deep / 2.0, middle), (gap + into, middle)], stuff);
    }

    /// Solder around a lead on the side opposite to the part.
    fn joint(&self, p: &Pad, lead: f64, s: &mut Shape, tin: u8) {
        if self.body.leads_mm < self.board {
            return;
        }
        let height = (self.body.leads_mm - self.board).min(0.9);
        let ring = |w: f64, h: f64, z: f64| {
            let r = RectMm { x0: p.x - w / 2.0, y0: p.y - h / 2.0, x1: p.x + w / 2.0, y1: p.y + h / 2.0 };
            rounded(r, w.min(h) / 2.0 - 1e-3, -self.board - z)
        };
        let (w, h) = (0.92 * p.w, 0.92 * p.h);
        let (lw, lh) = (lead * 1.25 + (p.w - p.w.min(p.h)), lead * 1.25 + (p.h - p.w.min(p.h)));
        let part = |k: f64| (lw + (w - lw) * k, lh + (h - lh) * k);
        let (a, b) = (part(0.62), part(0.25));
        s.loft(&[ring(lw, lh, height), ring(b.0, b.1, 0.6 * height), ring(a.0, a.1, 0.25 * height), ring(w, h, 0.0)], tin);
    }

    /// Square pins in blocks of plastic.
    fn header(&self, stuffs: &mut Palette) -> Shape {
        let (own, gold, tin) = (stuffs.plastic(&self.body.color), stuffs.add(GOLD), stuffs.add(TIN));
        let pins: Vec<&Pad> = self.pads(PadKind::Tht).collect();
        let gap = |a: &Pad, b: &Pad| (a.x - b.x).hypot_(a.y - b.y);
        let pitch =
            (0..pins.len()).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| gap(pins[i], pins[j])).fold(f64::INFINITY, f64::min);
        let open = self.top - self.low > 4.0;
        let block = if open { self.low + 2.5f64.min(0.45 * (self.top - self.low)) } else { self.top };
        let mut s = Shape::default();
        let fits = pitch.is_finite() && (self.plan.width().min(self.plan.height()) - pitch).abs() < 0.2 * pitch;
        if fits {
            // One block a pin, its corners cut.
            for p in &pins {
                let (h, c) = (pitch / 2.0, 0.18 * pitch);
                let corners = [(-h + c, -h), (h - c, -h), (h, -h + c), (h, h - c), (h - c, h), (-h + c, h), (-h, h - c), (-h, -h + c)];
                let ring = |k: f64, z: f64| corners.iter().map(|q| [p.x + k * q.0, p.y + k * q.1, z]).collect::<Vec<_>>();
                s.loft(&[ring(1.0, self.low), ring(1.0, block - 0.1), ring(0.94, block)], own);
            }
        } else {
            s.block(self.plan, (self.low, block), 0.15, own);
        }
        for p in &pins {
            let hole = p.drill.map_or(0.8, |d| d.0.min(d.1));
            let lead = (0.6 * hole).min(0.7);
            self.pin(p, lead, if open { self.top } else { self.low + 0.3 }, gold, &mut s);
            self.joint(p, lead, &mut s, tin);
        }
        self.legs(&mut s, stuffs);
        s
    }

    /// Where the plug comes from, a step of length one.
    fn mouth(&self) -> Point {
        let plug = self.body.openings.iter().find(|o| o.kind == OpeningKind::Plug);
        let faces = self.fp.edge.map(|e| e.faces).unwrap_or_else(|| {
            let (dx, dy) = plug.map_or((0.0, -1.0), |o| (o.at_mm.0 - self.centre.0, o.at_mm.1 - self.centre.1));
            match (dx.abs() > dy.abs(), dx > 0.0, dy > 0.0) {
                (true, true, _) => Side::Right,
                (true, false, _) => Side::Left,
                (false, _, true) => Side::Top,
                (false, _, false) => Side::Bottom,
            }
        });
        match faces {
            Side::Right => (1.0, 0.0),
            Side::Left => (-1.0, 0.0),
            Side::Top => (0.0, 1.0),
            Side::Bottom => (0.0, -1.0),
        }
    }

    /// A block of plastic with a hole for every wire.
    fn housing(&self, stuffs: &mut Palette) -> Shape {
        let (own, dark) = (stuffs.plastic(&self.body.color), stuffs.add(BLACK));
        let mut s = Shape::default();
        s.block(self.plan, (self.low, self.top), 0.15, own);
        let out = self.mouth();
        let front = if out.0 != 0.0 { self.plan.width() / 2.0 } else { self.plan.height() / 2.0 };
        // Contacts one behind the other share a hole.
        let across = |p: &Pad| (p.y - self.centre.1) * out.0 - (p.x - self.centre.0) * out.1;
        let mut wires: Vec<f64> = self.fp.pads.iter().filter(|p| p.kind != PadKind::Npth).map(across).collect();
        wires.sort_by(f64::total_cmp);
        wires.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        let height = self.top - self.low;
        let radius = 0.3 * wires.windows(2).map(|w| w[1] - w[0]).fold(height, f64::min);
        let plug = self.body.openings.iter().find(|o| o.kind == OpeningKind::Plug);
        let middle = plug.map_or(0.5 * height, |o| o.at_mm.2 - self.low).clamp(radius, height - radius) + self.low;
        for v in wires {
            let ring = circle((v, middle), radius, front + 0.01);
            let place = |[v, z, u]: Point3| [self.centre.0 + u * out.0 - v * out.1, self.centre.1 + u * out.1 + v * out.0, z];
            s.lid(&ring.into_iter().map(place).collect::<Vec<_>>(), false, dark);
        }
        self.legs(&mut s, stuffs);
        self.through(&mut s, self.low + 0.3, stuffs);
        s
    }

    /// A shell of sheet metal, open towards the plug, a tongue inside.
    fn socket(&self, stuffs: &mut Palette) -> Shape {
        let (steel, dark, gold) = (stuffs.add(STEEL), stuffs.add(BLACK), stuffs.add(GOLD));
        let out = self.mouth();
        let (long, wide) = if out.0 != 0.0 { (self.plan.width(), self.plan.height()) } else { (self.plan.height(), self.plan.width()) };
        let (z0, z1) = (self.low, self.top);
        let height = z1 - z0;
        let corner = if height < 5.0 { 0.39 * height } else { 0.5 };
        let wall = (0.09 * height).clamp(0.15, 0.3);
        // A cross-section stands upright: its x lies across, its y is the height.
        let ring = |inset: f64, u: f64| -> Vec<Point3> {
            let r = RectMm { x0: -wide / 2.0 + inset, y0: z0 + inset, x1: wide / 2.0 - inset, y1: z1 - inset };
            let place = |[v, z, _]: Point3| [self.centre.0 + u * out.0 - v * out.1, self.centre.1 + u * out.1 + v * out.0, z];
            rounded(r, corner - inset, 0.0).into_iter().map(place).collect()
        };
        let (back, front) = (-long / 2.0, long / 2.0);
        let deep = front - 0.8 * long;
        let mut s = Shape::default();
        s.lid(&ring(0.0, back), true, steel);
        s.tube(&[ring(0.0, back), ring(0.0, front - 0.1), ring(0.1, front), ring(wall, front), ring(wall, front - 0.3)], steel);
        s.tube(&[ring(wall, front - 0.3), ring(wall, deep)], steel);
        s.lid(&ring(wall, deep), false, dark);
        if height < 5.0 {
            let slab = |s: &mut Shape, from: f64, to: f64, half: f64, z: Point, stuff: u8| {
                let corner = |u: f64, v: f64| (self.centre.0 + u * out.0 - v * out.1, self.centre.1 + u * out.1 + v * out.0);
                let (a, b) = (corner(from, -half), corner(to, half));
                s.block(RectMm { x0: a.0.min(b.0), y0: a.1.min(b.1), x1: a.0.max(b.0), y1: a.1.max(b.1) }, z, 0.0, stuff);
            };
            let middle = (z0 + z1) / 2.0;
            let half = 0.375 * (wide - 2.0 * wall);
            slab(&mut s, deep - 0.1, front - 0.75, half, (middle - 0.35, middle + 0.35), dark);
            slab(&mut s, deep, front - 1.3, 0.9 * half, (middle - 0.36, middle + 0.36), gold);
        }
        self.legs(&mut s, stuffs);
        // The shell stands on tabs that go through the board.
        for p in self.pads(PadKind::Tht) {
            let (w, h) = p.drill.unwrap_or((0.8, 0.8));
            let (w, h) = (0.42 * w, 0.42 * h);
            let r = RectMm { x0: p.x - w, y0: p.y - h, x1: p.x + w, y1: p.y + h };
            s.block(r, (-self.body.leads_mm, z0 + 0.35 * height), 0.0, steel);
        }
        s
    }

    fn button(&self, stuffs: &mut Palette) -> Shape {
        let (cover, dark) = (stuffs.add(Stuff { rgb: rgb(&self.body.color).unwrap_or(STEEL.rgb), ..STEEL }), stuffs.add(BLACK));
        let rest = self.body.openings.iter().find(|o| o.kind == OpeningKind::Button).map_or(self.top, |o| o.at_mm.2);
        let height = self.top - self.low;
        let plate = self.low + if height > 2.5 { (0.65 * height).min(3.4) } else { 0.72 * height };
        let mut s = Shape::default();
        s.block(self.plan, (self.low, self.low + 0.45 * (plate - self.low)), 0.0, dark);
        s.block(inside(self.plan, 0.05), (self.low + 0.45 * (plate - self.low), plate), 0.12, cover);
        let radius = 0.32 * self.body.size_mm.0.min(self.body.size_mm.1);
        s.disc(self.centre, radius + 0.25, (plate - 0.05, plate + 0.01), 0.0, dark);
        s.disc(self.centre, radius, (plate - 0.05, rest.max(plate + 0.1)), 0.1, dark);
        self.legs(&mut s, stuffs);
        self.through(&mut s, self.low + 0.3, stuffs);
        s
    }

    /// A case with a shaft for a knob. How thick that is the package does not say: some four fifths of its hole, as where a bush of 7 mm goes
    /// with a shaft of 6.
    fn knob(&self, stuffs: &mut Palette) -> Shape {
        let steel = stuffs.add(STEEL);
        let case = stuffs.add(Stuff { rgb: rgb(&self.body.color).unwrap_or(STEEL.rgb), ..STEEL });
        let mut s = Shape::default();
        s.block(self.plan, (self.low, self.top), 0.12, case);
        for o in self.body.openings.iter().filter(|o| o.kind == OpeningKind::Shaft) {
            s.disc((o.at_mm.0, o.at_mm.1), 0.4 * o.clear_mm().0, (self.top - 0.05, o.at_mm.2.max(self.top + 0.1)), 0.3, steel);
        }
        self.legs(&mut s, stuffs);
        self.through(&mut s, self.low + 0.3, stuffs);
        s
    }

    /// A display on a board of its own, or one that lies flat on ours.
    fn display(&self, stuffs: &mut Palette) -> Shape {
        let (own, glass, dark, gold, tin) =
            (stuffs.plastic(&self.body.color), stuffs.add(GLASS), stuffs.add(BLACK), stuffs.add(GOLD), stuffs.add(TIN));
        let mut s = Shape::default();
        let window = self.body.openings.iter().find(|o| o.kind == OpeningKind::Window);
        let face = window.map_or(self.top, |o| o.at_mm.2.min(self.top));
        let raised = self.low > 0.5 && face - self.low > 2.0;
        let (pane, plate) = if raised { (face - 1.4, face - 2.6) } else { (self.low + 0.6 * (face - self.low), self.low) };
        // Holes of the module for screws line up with those in our board.
        let mut board = nihilo_mech::Solid::new("", "");
        let r = self.plan;
        board.add(plate, pane, &[nihilo_geom::exact::rounded_rect((r.x0, r.y0), (r.x1, r.y1), 0.5)]);
        for p in self.pads(PadKind::Npth) {
            if let Some((w, _)) = p.drill.filter(|_| raised) {
                board.cut(plate, pane, &[nihilo_geom::exact::circle((p.x, p.y), w / 2.0)]);
            }
        }
        s.mesh(&board.mesh(), own);
        let panel = match window {
            // Below the picture the glass has room for its controller.
            Some(o) => {
                let ((x, y), (w, h)) = ((o.at_mm.0, o.at_mm.1), o.size_mm);
                let (side, above, below) = (0.09 * w, 0.12 * h, 0.5 * h);
                RectMm {
                    x0: (x - w / 2.0 - side).max(r.x0),
                    y0: (y - h / 2.0 - below).max(r.y0),
                    x1: (x + w / 2.0 + side).min(r.x1),
                    y1: (y + h / 2.0 + above).min(r.y1),
                }
            }
            None => inside(r, 0.03 * r.width().min(r.height())),
        };
        s.block(panel, (pane, face - 0.01), 0.1, glass);
        if raised {
            // Something is always soldered to its back.
            let back = |x: f64, y: f64, w: f64, h: f64| RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 };
            for (x, y) in [(-0.25, 0.1), (0.1, 0.12), (0.28, 0.08)] {
                let at = back(self.centre.0 + x * r.width(), self.centre.1 + y * r.height(), 0.08 * r.width(), 0.05 * r.width());
                s.block(at, (self.low, plate), 0.0, dark);
            }
        }
        for p in self.pads(PadKind::Tht) {
            let lead = 0.6 * p.drill.map_or(1.0, |d| d.0.min(d.1));
            self.pin(p, lead, if raised { self.top } else { pane }, gold, &mut s);
            self.joint(p, lead, &mut s, tin);
            if raised {
                let h = 1.27;
                s.block(RectMm { x0: p.x - h, y0: p.y - h, x1: p.x + h, y1: p.y + h }, (0.0, plate.min(2.5)), 0.0, dark);
                let ring = |r: f64, z: f64| circle((p.x, p.y), r, z);
                s.loft(&[ring(0.8, pane), ring(0.55, pane + 0.25), ring(0.42, pane + 0.6)], tin);
            }
        }
        self.legs(&mut s, stuffs);
        s
    }
}

/// Colours that parts are sold in.
fn named(colour: &str) -> Option<[u8; 3]> {
    Some(match colour {
        "red" => [255, 48, 40],
        "orange" | "amber" => [255, 140, 20],
        "yellow" => [255, 205, 40],
        "green" => [50, 220, 90],
        "blue" => [60, 110, 255],
        "white" => [250, 250, 255],
        "warm-white" => [255, 225, 175],
        _ => return rgb(colour),
    })
}

/// The colour in which a light shines when nothing else is known about it.
pub fn light_colour(p: &Part) -> Rgb {
    Rgb(p.options.get("color").and_then(|c| named(c)).unwrap_or([255, 255, 255]))
}

pub fn colour_named(name: &str) -> Rgb {
    Rgb(named(name).unwrap_or([255, 255, 255]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};
    use std::collections::HashMap;

    /// Triangles that hang together, as places of corners.
    fn pieces(s: &Shape) -> Vec<Vec<[[i64; 3]; 3]>> {
        let place = |i: u32| s.points[i as usize].map(|v| (f64::from(v) * 1e4).round() as i64);
        let mut sets: Vec<Vec<[[i64; 3]; 3]>> = Vec::new();
        for (t, _) in &s.faces {
            let t = t.map(place);
            let (with, mut rest): (Vec<_>, Vec<_>) = sets.into_iter().partition(|set| set.iter().flatten().any(|p| t.contains(p)));
            rest.push(with.into_iter().flatten().chain([t]).collect());
            sets = rest;
        }
        sets
    }

    /// Whatever encloses something shows its outer side: light would fall into
    /// it instead of on it.
    #[test]
    fn bodies_face_outwards() {
        let mut p = Project::detached();
        p.overlay.insert("hw/main.nhl".into(), include_str!("../../tests/view/zoo.nhl").into());
        let c = compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let mut closed = 0;
        for (id, part) in d.real_parts() {
            for piece in pieces(&shape(&d, id, &mut Palette::default())) {
                let mut edges: HashMap<_, i32> = HashMap::new();
                for [a, b, c] in &piece {
                    for (from, to) in [(a, b), (b, c), (c, a)] {
                        *edges.entry((from.min(to), from.max(to))).or_default() += if from < to { 1 } else { -1 };
                    }
                }
                if edges.values().any(|n| *n != 0) {
                    continue;
                }
                let volume: i128 = (piece.iter())
                    .map(|[a, b, c]| {
                        let (a, b, c) = (a.map(i128::from), b.map(i128::from), c.map(i128::from));
                        (0..3).map(|i| a[i] * (b[(i + 1) % 3] * c[(i + 2) % 3] - b[(i + 2) % 3] * c[(i + 1) % 3])).sum::<i128>()
                    })
                    .sum();
                assert!(volume > 0, "{}: a piece of {} triangles is inside out", part.path, piece.len());
                closed += 1;
            }
        }
        assert!(closed > 150, "{closed}");
        // A knob is as high as its shaft, which is 6 mm thick in the datasheet.
        let knob = shape(&d, d.part_by_path("旋钮").unwrap(), &mut Palette::default());
        let above: Vec<[f32; 3]> = knob.points.iter().copied().filter(|p| p[2] > 5.0).collect();
        let far = |of: fn(&[f32; 3]) -> f32| above.iter().map(of).fold(0.0, f32::max);
        assert!((far(|p| p[2]) - 24.5).abs() < 1e-3, "{}", far(|p| p[2]));
        assert!((far(|p| p[0].hypot(p[1])) - 3.0).abs() < 0.05, "{}", far(|p| p[0].hypot(p[1])));
    }

    /// Holes that wires are soldered into are drawn as holes, though their package keeps room for the solder; a plug as wide has a body.
    #[test]
    fn holes_for_wires_have_no_body() {
        let part = |name: &str, class: &str| {
            format!(
                "part {name} {{ class {class}; pin 1 A passive; pin 2 B passive
                     footprint \"F{name}\" {{ pad 1 tht circle 1.8mm x 1.8mm at 0mm 0mm drill 0.9mm; pad 2 tht circle 1.8mm x 1.8mm at 4mm 0mm drill 0.9mm }}
                     body 6mm x 0.4mm x 0.05mm leads 2mm color \"#1c1c1f\" }}\n"
            )
        };
        let text = part("Wires", "test-point")
            + &part("Plug", "connector")
            + "device X { net GND ground; net V 5V; a: Wires; b: Plug; a.A -- V; a.B -- GND; b.A -- V; b.B -- GND }";
        let mut p = Project::detached();
        p.overlay.insert("hw/main.nhl".into(), text);
        let c = compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let count = |name: &str| pieces(&shape(&d, d.part_by_path(name).unwrap(), &mut Palette::default())).len();
        assert_eq!(count("a"), 0);
        assert!(count("b") > 0);
    }

    /// Whether every lead in a hole hangs together with the body: the band around a battery in two slots
    /// far beside it, a resistor that stands or lies above the board, a hole off the corner.
    #[test]
    fn every_lead_reaches_its_body() {
        type Room = [(i64, i64); 3];
        let part = |name: &str, class: &str, pads: &str, body: &str| {
            format!(
                "part {name} {{ class {class}; pin 1 A passive; pin 2 B passive
                     footprint \"F{name}\" {{ {pads} }}
                     body {body} leads 3mm color \"#c9c9c4\" }}\n"
            )
        };
        let round = |x: f64, y: f64| {
            format!("pad 1 tht circle 1.8mm x 1.8mm at 0mm 0mm drill 0.9mm; pad 2 tht circle 1.8mm x 1.8mm at {x}mm {y}mm drill 0.9mm")
        };
        let slots = "pad 1 tht oval 3mm x 12mm at -12.5mm 0mm drill 2mm x 11mm; pad 2 tht oval 3mm x 12mm at 12.5mm 0mm drill 2mm x 11mm";
        let text = part("Band", "other", slots, "19mm x 10mm x 1.5mm at 0mm 0mm 22mm")
            + &part("Lying", "resistor", &round(10.16, 0.0), "6.3mm x 2.5mm x 2.5mm at 5.08mm 0mm 1mm")
            + &part("Standing", "resistor", &round(0.0, 2.54), "2.5mm x 2.5mm x 6.3mm at 0mm 0mm 1mm")
            + &part("Corner", "other", &round(9.0, 7.0), "6mm x 4mm x 3mm at 0mm 0mm 5mm")
            + &part("Plug", "connector", &round(0.0, 6.0), "6mm x 4mm x 6mm at 0mm 0mm 0mm")
            + "device X { net GND ground; net V 5V; a: Band; b: Lying; c: Standing; d: Corner; e: Plug\n
                 a.A -- V; a.B -- GND; b.A -- V; b.B -- GND; c.A -- V; c.B -- GND; d.A -- V; d.B -- GND; e.A -- V; e.B -- GND }";
        let mut p = Project::detached();
        p.overlay.insert("hw/main.nhl".into(), text);
        let c = compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        for (id, part) in d.real_parts() {
            let boxes: Vec<Room> = pieces(&shape(&d, id, &mut Palette::default()))
                .iter()
                .map(|piece| {
                    let along = |i: usize| piece.iter().flatten().map(move |p| p[i]);
                    [0, 1, 2].map(|i| (along(i).min().unwrap(), along(i).max().unwrap()))
                })
                .collect();
            let (leads, mut hangs): (Vec<&Room>, Vec<&Room>) = boxes.iter().partition(|b| b[2].0 < -26_000);
            // From the largest piece, the body, to whatever touches it.
            hangs.sort_by_key(|b| std::cmp::Reverse(b.iter().map(|(low, high)| i128::from(high - low)).product::<i128>()));
            let touch = |a: &Room, b: &Room| (0..3).all(|i| a[i].0 <= b[i].1 && b[i].0 <= a[i].1);
            assert_eq!(leads.len(), 2, "{}", part.path);
            for lead in leads {
                let joined = |b: &&Room| touch(lead, b) && touch(hangs[0], b);
                assert!(hangs.iter().any(joined), "{}: a lead ends beside the body, at {:?}", part.path, lead[2]);
            }
        }
        // As wide as the slot lets it be, not a wire.
        let band = d.real_parts().find(|(_, x)| x.path == "a").unwrap().0;
        let s = shape(&d, band, &mut Palette::default());
        let widest = s.points.iter().filter(|p| p[2] < -2.0).map(|p| p[1].abs()).fold(0.0, f32::max);
        assert!((5.0..5.5).contains(&widest), "{widest}");
    }

    /// Only what has a shell of metal is drawn with one. Terminals for wires are plastic, with
    /// a dark hole for every wire on the side from which it comes.
    #[test]
    fn terminals_are_plastic() {
        let part = |name: &str, tabs: &str| {
            format!(
                "part {name} {{ class connector; pin 1,3 A passive; pin 2,4 B passive{tabs}
                     footprint \"F{name}\" {{
                         pad 1 rect 2mm x 6mm at -2mm -4.6mm; pad 3 rect 2mm x 3.5mm at -2mm 4.6mm
                         pad 2 rect 2mm x 6mm at 2mm -4.6mm; pad 4 rect 2mm x 3.5mm at 2mm 4.6mm
                         {}
                     }}
                     body 7.9mm x 11.5mm x 4.5mm leads 1mm color \"#c9c9c4\"
                     opening plug 7.9mm x 3.9mm at 0mm -7.2mm 2.2mm }}\n",
                if tabs.is_empty() { "" } else { "pad S tht circle 1.6mm x 1.6mm at 4.5mm 0mm drill 0.8mm" }
            )
        };
        let mut p = Project::detached();
        let text = part("Terminal", "") + &part("Socket", "; pin S SHELL passive");
        let text = text
            + "device X { net GND ground; net V 5V; t: Terminal; s: Socket; t.A -- V; t.B -- GND; s.A -- V; s.B -- GND; s.SHELL -- GND }";
        p.overlay.insert("hw/main.nhl".into(), text);
        let c = compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let drawn = |path: &str| {
            let (id, _) = d.real_parts().find(|(_, x)| x.path == path).unwrap();
            let mut stuffs = Palette::default();
            let shape = shape(&d, id, &mut stuffs);
            (stuffs.0.contains(&STEEL), stuffs.0.iter().position(|s| *s == BLACK), shape)
        };
        let (steel, dark, shape) = drawn("t");
        assert!(!steel);
        let holes: Vec<f32> = shape
            .faces
            .iter()
            .filter(|(_, stuff)| Some(usize::from(*stuff)) == dark)
            .map(|(t, _)| shape.points[t[0] as usize][0])
            .collect();
        assert!(holes.iter().any(|x| *x < 0.0) && holes.iter().any(|x| *x > 0.0));
        assert!(drawn("s").0);
    }
}
