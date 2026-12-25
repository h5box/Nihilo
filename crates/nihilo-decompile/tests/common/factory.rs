//! Writes factory files in the ways of several programs, after docs/FAB.md and the
//! Gerber standard. Independent of the code that Nihilo builds with.

use super::layout::{bare_holes, contacts, real, slot};
use nihilo_geom::{Point, Shape, font};
use nihilo_ir::{Copper, Design, Face, Layout, PadKind, PadShape, Placement};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Labels {
    None,
    /// `G04 #@! TO.N,GND*`
    Comments,
    /// `%TO.N,GND*%`
    Real,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lists {
    None,
    /// Bill of materials and placement list for the assembler, docs/FAB.md.
    Assembler,
    /// The placement list of KiCad, angles as drawn.
    Drawing,
}

#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub labels: Labels,
    pub inch: bool,
    pub lists: Lists,
    /// `.GTL`, else `-F_Cu.gbr`.
    pub protel: bool,
    pub one_drill_file: bool,
    /// Where the lower left corner of the board lies in the files.
    pub origin: Point,
}

pub const PLAIN: Style =
    Style { labels: Labels::Comments, inch: false, lists: Lists::Assembler, protel: true, one_drill_file: false, origin: (0.0, 0.0) };

/// One Gerber file.
struct Film<'a> {
    style: &'a Style,
    apertures: BTreeMap<String, usize>,
    macros: Vec<String>,
    body: String,
    current: usize,
}

impl Film<'_> {
    fn new(style: &Style) -> Film<'_> {
        Film { style, apertures: BTreeMap::new(), macros: Vec::new(), body: String::new(), current: 0 }
    }
    fn length(&self, mm: f64) -> f64 {
        if self.style.inch { mm / 25.4 } else { mm }
    }
    fn point(&self, p: Point) -> String {
        let scale = if self.style.inch { 1e6 / 25.4 } else { 1e6 };
        let n = |v: f64| (v * scale).round() as i64;
        format!("X{}Y{}", n(p.0 + self.style.origin.0), n(p.1 + self.style.origin.1))
    }
    fn aperture(&mut self, what: String) {
        let next = 10 + self.apertures.len();
        let d = *self.apertures.entry(what).or_insert(next);
        if d != self.current {
            let _ = writeln!(self.body, "D{d}*");
            self.current = d;
        }
    }
    fn attribute(&mut self, text: &str) {
        match self.style.labels {
            Labels::None => {}
            Labels::Comments => {
                let _ = writeln!(self.body, "G04 #@! {text}*");
            }
            Labels::Real => {
                let _ = writeln!(self.body, "%{text}*%");
            }
        }
    }
    fn pad(&mut self, shape: PadShape, (w, h): (f64, f64), rot: f64, at: Point) {
        let quarter = (rot / 90.0).round();
        let straight = (rot - 90.0 * quarter).abs() < 1e-9;
        let size = if quarter as i64 % 2 == 0 { (w, h) } else { (h, w) };
        let (lw, lh) = (self.length(size.0), self.length(size.1));
        match shape {
            PadShape::Circle => self.aperture(format!("C,{:.6}", self.length(w))),
            PadShape::Rect if straight => self.aperture(format!("R,{lw:.6}X{lh:.6}")),
            PadShape::Oval if straight => self.aperture(format!("O,{lw:.6}X{lh:.6}")),
            _ => {
                let corner = match shape {
                    PadShape::Rect => 0.0,
                    PadShape::RoundRect => 0.25 * w.min(h),
                    _ => w.min(h) / 2.0,
                };
                let name = format!("P{}", self.macros.len());
                let text = turned(&name, self.length(w), self.length(h), self.length(corner), rot);
                // The same shape may be there under another name.
                let body = |t: &str| t.split_once('*').map_or(String::new(), |(_, b)| b.to_string());
                let known = self.macros.iter().find(|m| body(m) == body(&text)).map(|m| m[2..m.find('*').unwrap()].to_string());
                let name = known.unwrap_or_else(|| {
                    self.macros.push(text);
                    name
                });
                self.aperture(name);
            }
        }
        let _ = writeln!(self.body, "{}D03*", self.point(at));
    }
    fn stroke(&mut self, from: Point, to: Point, width: f64) {
        self.aperture(format!("C,{:.6}", self.length(width)));
        let _ = writeln!(self.body, "{}D02*\n{}D01*", self.point(from), self.point(to));
    }
    fn region(&mut self, ring: &[Point]) {
        self.body.push_str("G36*\n");
        for (i, p) in ring.iter().chain(ring.first()).enumerate() {
            let _ = writeln!(self.body, "{}D0{}*", self.point(*p), if i == 0 { 2 } else { 1 });
        }
        self.body.push_str("G37*\n");
    }
    fn finish(self, function: &str) -> Vec<u8> {
        let mut out = String::from("G04 a board for the tests*\n");
        let function = format!("TF.FileFunction,{function}");
        match self.style.labels {
            Labels::None => {}
            Labels::Comments => out += &format!("G04 #@! {function}*\n"),
            Labels::Real => out += &format!("%{function}*%\n"),
        }
        out += if self.style.inch { "%FSLAX26Y26*%\n%MOIN*%\n" } else { "%FSLAX46Y46*%\n%MOMM*%\n" };
        out += "%LPD*%\nG01*\n";
        for m in &self.macros {
            let _ = writeln!(out, "%{m}%");
        }
        let mut list: Vec<(&String, &usize)> = self.apertures.iter().collect();
        list.sort_by_key(|(_, d)| **d);
        for (what, d) in list {
            let _ = writeln!(out, "%ADD{d}{what}*%");
        }
        out += &self.body;
        out += "M02*\n";
        out.into_bytes()
    }
}

/// A rectangle with round corners at any angle, as a macro.
fn turned(name: &str, w: f64, h: f64, corner: f64, rot: f64) -> String {
    let mut m = format!("AM{name}*");
    let (iw, ih) = (w - 2.0 * corner, h - 2.0 * corner);
    let _ = write!(m, "21,1,{w:.6},{ih:.6},0,0,{rot}*");
    if corner > 0.0 {
        if iw > 1e-9 {
            let _ = write!(m, "21,1,{iw:.6},{h:.6},0,0,{rot}*");
        }
        for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            let _ = write!(m, "1,1,{:.6},{:.6},{:.6},{rot}*", 2.0 * corner, sx * iw / 2.0, sy * ih / 2.0);
        }
    }
    m
}

pub fn files(design: &Design, layout: &Layout, style: &Style) -> Vec<(String, Vec<u8>)> {
    let name = |protel: &str, kicad: &str| if style.protel { format!("board.{protel}") } else { format!("board-{kicad}") };
    let mut out = vec![
        (name("GTL", "F_Cu.gbr"), copper(design, layout, style, Face::Top)),
        (name("GBL", "B_Cu.gbr"), copper(design, layout, style, Face::Bottom)),
        (name("GTS", "F_Mask.gbr"), openings(design, layout, style, Face::Top, false)),
        (name("GBS", "B_Mask.gbr"), openings(design, layout, style, Face::Bottom, false)),
        (name("GTP", "F_Paste.gbr"), openings(design, layout, style, Face::Top, true)),
        (name("GBP", "B_Paste.gbr"), openings(design, layout, style, Face::Bottom, true)),
        (name("GTO", "F_Silkscreen.gbr"), silk(design, layout, style, Face::Top)),
        (name("GBO", "B_Silkscreen.gbr"), silk(design, layout, style, Face::Bottom)),
        (name("GKO", "Edge_Cuts.gbr"), outline(design, style)),
    ];
    let (plated, bare) = drills(design, layout);
    if style.one_drill_file {
        let all: Vec<_> = plated.iter().chain(&bare).copied().collect();
        out.push(("board.drl".into(), excellon(&all, style)));
    } else {
        out.push(("board-PTH.drl".into(), excellon(&plated, style)));
        out.push(("board-NPTH.drl".into(), excellon(&bare, style)));
    }
    match style.lists {
        Lists::None => {}
        Lists::Assembler => {
            let (bom, cpl) = assembler(design, layout, style);
            out.push(("board-bom.csv".into(), bom.into_bytes()));
            out.push(("board-cpl.csv".into(), cpl.into_bytes()));
        }
        Lists::Drawing => out.push(("board-all-pos.csv".into(), drawing(design, layout, style).into_bytes())),
    }
    out
}

fn net_name(design: &Design, net: Option<usize>) -> String {
    net.map_or("N/C".into(), |n| design.nets[n].name.clone())
}

fn copper(design: &Design, layout: &Layout, style: &Style, layer: Face) -> Vec<u8> {
    let mut film = Film::new(style);
    for p in layout.pours.iter().filter(|p| p.layer == Copper(layer as u8)) {
        film.attribute(&format!("TO.N,{}", net_name(design, Some(p.net))));
        for polygon in &p.polygons {
            film.region(&polygon.outer);
            if !polygon.holes.is_empty() {
                film.body.push_str("%LPC*%\n");
                polygon.holes.iter().for_each(|h| film.region(h));
                film.body.push_str("%LPD*%\n");
            }
            film.body.push('\n');
        }
        film.attribute("TD");
    }
    for p in &layout.placements {
        let part = &design.parts[p.part];
        let def = design.def(p.part);
        for pad in design.footprint(p.part).pads.iter().filter(|x| x.kind == PadKind::Tht || x.kind == PadKind::Smd && p.face == layer) {
            let pin = def.pins.iter().position(|q| q.pads.contains(&pad.num));
            film.attribute(&format!("TO.P,{},{},{}", part.refdes, pad.num, pin.map_or("", |q| def.pins[q].name.as_str())));
            film.attribute(&format!("TO.N,{}", net_name(design, pin.and_then(|q| part.pins[q]))));
            film.pad(pad.shape, (pad.w, pad.h), p.rot_deg, p.apply((pad.x, pad.y)));
            film.attribute("TD");
        }
    }
    for t in layout.tracks.iter().filter(|t| t.layer == Copper(layer as u8)) {
        film.attribute(&format!("TO.N,{}", net_name(design, Some(t.net))));
        film.stroke(t.from, t.to, t.width_mm);
    }
    film.attribute("TD");
    for v in &layout.vias {
        film.attribute(&format!("TO.N,{}", net_name(design, Some(v.net))));
        film.pad(PadShape::Circle, (v.diameter_mm, v.diameter_mm), 0.0, (v.x_mm, v.y_mm));
    }
    film.attribute("TD");
    film.finish(if layer == Face::Top { "Copper,L1,Top" } else { "Copper,L2,Bot" })
}

fn openings(design: &Design, layout: &Layout, style: &Style, layer: Face, paste: bool) -> Vec<u8> {
    let mut film = Film::new(style);
    for p in &layout.placements {
        for pad in &design.footprint(p.part).pads {
            let here = pad.kind == PadKind::Smd && p.face == layer || !paste && pad.kind == PadKind::Tht;
            if here && (!paste || pad.paste) {
                film.pad(pad.shape, (pad.w, pad.h), p.rot_deg, p.apply((pad.x, pad.y)));
            }
        }
    }
    let side = if layer == Face::Top { "Top" } else { "Bot" };
    film.finish(&format!("{},{side}", if paste { "Paste" } else { "Soldermask" }))
}

fn silk(design: &Design, layout: &Layout, style: &Style, layer: Face) -> Vec<u8> {
    let mut film = Film::new(style);
    for p in layout.placements.iter().filter(|p| p.face == layer) {
        let f = design.footprint(p.part);
        for s in &f.silk {
            film.stroke(p.apply(s.from), p.apply(s.to), 0.15);
        }
        if let Some(dot) = f.pin1_mark {
            film.pad(PadShape::Circle, (0.4, 0.4), 0.0, p.apply(dot));
        }
        let r = f.courtyard;
        let own = Placement { rot_deg: 0.0, ..*p };
        letters(&mut film, &design.parts[p.part].refdes, &own, (0.0, r.y1 + 0.7));
    }
    // Designators are written above.
    let named = |t: &str| design.parts.iter().any(|p| p.refdes == t);
    for t in layout.texts.iter().filter(|t| t.face == layer && !named(&t.text)) {
        let there = Placement { part: 0, x_mm: t.x_mm, y_mm: t.y_mm, rot_deg: t.rot_deg, face: t.face };
        letters(&mut film, &t.text, &there, (0.0, 0.0));
    }
    let side = if layer == Face::Top { "Top" } else { "Bot" };
    film.finish(&format!("Legend,{side}"))
}

/// Text of 1 mm, its middle at a point of a part.
fn letters(film: &mut Film, text: &str, p: &Placement, at: Point) {
    for line in font::strokes(text) {
        for ab in line.windows(2) {
            let to = |q: Point| p.apply((at.0 + q.0, at.1 + q.1));
            film.stroke(to(ab[0]), to(ab[1]), 0.15);
        }
    }
}

fn outline(design: &Design, style: &Style) -> Vec<u8> {
    let mut film = Film::new(style);
    let (w, h, r) = (design.board.width_mm, design.board.height_mm, design.board.corner_mm);
    film.aperture(format!("C,{:.6}", film.length(0.15)));
    let line = |film: &mut Film, to: Point, d: u8| {
        let _ = writeln!(film.body, "G01*\n{}D0{d}*", film.point(to));
    };
    line(&mut film, (r, 0.0), 2);
    for (to, end, centre) in [
        ((w - r, 0.0), (w, r), (0.0, r)),
        ((w, h - r), (w - r, h), (-r, 0.0)),
        ((r, h), (0.0, h - r), (0.0, -r)),
        ((0.0, r), (r, 0.0), (r, 0.0)),
    ] {
        line(&mut film, to, 1);
        if r > 0.0 {
            let scale = if style.inch { 1e6 / 25.4 } else { 1e6 };
            let (i, j) = ((centre.0 * scale).round() as i64, (centre.1 * scale).round() as i64);
            let _ = writeln!(film.body, "G75*\nG03*\n{}I{i}J{j}D01*", film.point(end));
        }
    }
    film.finish("Profile,NP")
}

type Bore = (Point, Point, f64);

fn drills(design: &Design, layout: &Layout) -> (Vec<Bore>, Vec<Bore>) {
    let mut plated: Vec<Bore> = layout.vias.iter().map(|v| ((v.x_mm, v.y_mm), (v.x_mm, v.y_mm), v.drill_mm)).collect();
    for p in &layout.placements {
        for pad in design.footprint(p.part).pads.iter().filter(|x| x.kind == PadKind::Tht) {
            plated.push(slot(p, (pad.x, pad.y), pad.drill.expect("a plated pad has a hole")));
        }
    }
    (plated, bare_holes(design, layout))
}

fn excellon(holes: &[Bore], style: &Style) -> Vec<u8> {
    let scale = if style.inch { 1.0 / 25.4 } else { 1.0 };
    let digits = if style.inch { 5 } else { 3 };
    let number = |v: f64| format!("{:.digits$}", v * scale);
    let mut tools: BTreeMap<String, Vec<&Bore>> = BTreeMap::new();
    for h in holes {
        tools.entry(number(h.2)).or_default().push(h);
    }
    let mut out = format!("M48\n{}\n", if style.inch { "INCH,TZ" } else { "METRIC,TZ" });
    for (i, d) in tools.keys().enumerate() {
        let _ = writeln!(out, "T{:02}C{d}", i + 1);
    }
    out += "%\nG90\nG05\n";
    let place = |p: Point| format!("X{}Y{}", number(p.0 + style.origin.0), number(p.1 + style.origin.1));
    for (i, holes) in tools.values().enumerate() {
        let _ = writeln!(out, "T{:02}", i + 1);
        for (a, b, _) in holes.iter() {
            let _ = if a == b { writeln!(out, "{}", place(*a)) } else { writeln!(out, "{}G85{}", place(*a), place(*b)) };
        }
    }
    (out + "M30\n").into_bytes()
}

fn on_line(design: &Design, layout: &Layout) -> Vec<Placement> {
    let bought = |p: &&Placement| {
        let s = &design.parts[p.part].source;
        s.lcsc.is_some() && !s.by_hand
    };
    let mut out: Vec<Placement> = layout.placements.iter().filter(bought).copied().collect();
    out.sort_by_key(|p| nihilo_ir::natural(&design.parts[p.part].refdes));
    out
}

fn value(design: &Design, part: usize) -> String {
    let p = &design.parts[part];
    p.value.map_or_else(|| p.source.mpn.clone(), |v| v.to_string())
}

fn assembler(design: &Design, layout: &Layout, style: &Style) -> (String, String) {
    let parts = on_line(design, layout);
    let mut lines: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for p in &parts {
        lines.entry(design.parts[p.part].source.lcsc.clone().unwrap()).or_default().push(p.part);
    }
    let mut bom = String::from("Comment,Designator,Footprint,JLCPCB Part #\n");
    for (lcsc, parts) in &lines {
        let names: Vec<&str> = parts.iter().map(|p| design.parts[*p].refdes.as_str()).collect();
        let _ = writeln!(bom, "\"{}\",\"{}\",{},{lcsc}", value(design, parts[0]), names.join(","), design.footprint(parts[0]).name);
    }
    let mut cpl = String::from("Designator,Mid X,Mid Y,Layer,Rotation\n");
    for p in &parts {
        let part = &design.parts[p.part];
        let (x, y, rot) = p.cpl(&part.source.cpl.unwrap_or_default());
        let side = if p.face == Face::Top { "Top" } else { "Bottom" };
        let _ = writeln!(cpl, "{},{:.4}mm,{:.4}mm,{side},{rot:.2}", part.refdes, x + style.origin.0, y + style.origin.1);
    }
    (bom, cpl)
}

fn drawing(design: &Design, layout: &Layout, style: &Style) -> String {
    let mut out = String::from("Ref,Val,Package,PosX,PosY,Rot,Side\n");
    for p in &layout.placements {
        let part = &design.parts[p.part];
        let rot = if p.face == Face::Top { p.rot_deg } else { p.rot_deg + 180.0 };
        let side = if p.face == Face::Top { "top" } else { "bottom" };
        let _ = writeln!(
            out,
            "\"{}\",\"{}\",\"{}\",{:.6},{:.6},{:.6},{side}",
            part.refdes,
            value(design, p.part),
            design.footprint(p.part).name,
            p.x_mm + style.origin.0,
            p.y_mm + style.origin.1,
            rot.rem_euclid(360.0)
        );
    }
    out
}

/// Copper that belongs to nothing else, for tests that damage a board.
pub fn blob(shape: &Shape) -> Vec<Point> {
    shape.polygon(0.005)
}

/// Names of the parts that no list mentions.
pub fn unlisted(design: &Design, layout: &Layout) -> Vec<usize> {
    let listed: Vec<usize> = on_line(design, layout).iter().map(|p| p.part).collect();
    real(design).into_iter().filter(|p| !listed.contains(p)).collect()
}

/// How many pads a board has.
pub fn pad_count(design: &Design, layout: &Layout) -> usize {
    contacts(design, layout).len()
}
