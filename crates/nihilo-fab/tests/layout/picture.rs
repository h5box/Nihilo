//! A layout as a picture, for people to look at. Copper of the component side
//! is red, of the solder side blue.

use nihilo_geom::copper::{holes, pieces};
use nihilo_geom::surface::printed;
use nihilo_geom::{Point, Shape, place};
use nihilo_ir::*;
use std::fmt::Write;

/// Pixels per millimetre.
const SCALE: f64 = 24.0;

pub struct View {
    /// The solder side, turned over around the vertical axis.
    pub below: bool,
    /// Connections as straight lines, given as `(net, from, to)`.
    pub wires: Vec<(NetId, Point, Point)>,
}

struct Canvas {
    out: String,
    width: f64,
    height: f64,
    mirrored: bool,
}

impl Canvas {
    fn at(&self, p: Point) -> Point {
        let x = if self.mirrored { self.width - p.0 } else { p.0 };
        ((x + 1.0) * SCALE, (self.height - p.1 + 1.0) * SCALE)
    }
    fn polygon(&mut self, ring: &[Point], style: &str) {
        let points: Vec<String> = ring.iter().map(|p| self.at(*p)).map(|p| format!("{:.1},{:.1}", p.0, p.1)).collect();
        let _ = writeln!(self.out, "<polygon points=\"{}\" {style}/>", points.join(" "));
    }
    fn shape(&mut self, s: &Shape, style: &str) {
        self.polygon(&s.polygon(0.01), style);
    }
    fn line(&mut self, a: Point, b: Point, width: f64, colour: &str) {
        let (a, b) = (self.at(a), self.at(b));
        let _ = writeln!(
            self.out,
            "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{colour}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
            a.0,
            a.1,
            b.0,
            b.1,
            width * SCALE
        );
    }
}

pub fn svg(d: &Design, l: &Layout, view: &View) -> String {
    let (w, h) = (d.board.width_mm, d.board.height_mm);
    let mut c = Canvas { out: String::new(), width: w, height: h, mirrored: view.below };
    let size = ((w + 2.0) * SCALE, (h + 2.0) * SCALE);
    let _ = writeln!(c.out, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.0}\" height=\"{:.0}\">", size.0, size.1);
    let _ = writeln!(c.out, "<rect width=\"{:.0}\" height=\"{:.0}\" fill=\"#ffffff\"/>", size.0, size.1);
    c.shape(&place::outline(&d.board, 0.0), "fill=\"#f3f1e7\" stroke=\"#333333\" stroke-width=\"2\"");
    let near = if view.below { Face::Bottom } else { Face::Top };
    for layer in [near.other(), near] {
        let (copper, area) = if layer == Face::Top { ("#c83232", "#f0b8b0") } else { ("#3264c8", "#b8c8f0") };
        for p in l.pours.iter().filter(|p| p.layer == Copper(layer as u8) && layer == near).flat_map(|p| &p.polygons) {
            c.polygon(&p.outer, &format!("fill=\"{area}\""));
            for hole in &p.holes {
                c.polygon(hole, "fill=\"#f3f1e7\"");
            }
        }
        let faint = if layer == near { "" } else { " fill-opacity=\"0.35\"" };
        for piece in pieces(d, l, Copper(layer as u8)) {
            c.shape(&piece.shape, &format!("fill=\"{copper}\"{faint}"));
        }
    }
    for hole in holes(d, l) {
        c.shape(&hole.shape, "fill=\"#ffffff\" stroke=\"#555555\" stroke-width=\"1\"");
    }
    for hole in &d.board.holes {
        c.shape(&Shape::disc((hole.x_mm, hole.y_mm), hole.keepout_mm), "fill=\"none\" stroke=\"#999999\" stroke-width=\"1\"");
    }
    for p in &l.placements {
        let fp = d.footprint(p.part);
        let body = d.body(p.part);
        let ((x, y, _), (bw, bh, _)) = (body.offset_mm, body.size_mm);
        let plan = RectMm { x0: x - bw / 2.0, y0: y - bh / 2.0, x1: x + bw / 2.0, y1: y + bh / 2.0 };
        let (line, fill) = if p.face == near { ("#444444", "#00000022") } else { ("#aaaaaa", "none") };
        c.shape(&place::rect(p, &plan), &format!("fill=\"{fill}\" stroke=\"{line}\" stroke-width=\"1.5\""));
        c.shape(&place::rect(p, &fp.courtyard), &format!("fill=\"none\" stroke=\"{line}\" stroke-width=\"0.7\" stroke-dasharray=\"4,3\""));
    }
    for ink in printed(d, l, near) {
        c.line(ink.from, ink.to, ink.width_mm, "#101010");
    }
    for (net, a, b) in &view.wires {
        let colour = if d.nets[*net].is_supply() { "#d07000" } else { "#208040" };
        c.line(*a, *b, 0.06, colour);
    }
    for u in &l.unrouted {
        c.line(u.from, u.to, 0.12, "#ff00ff");
    }
    c.out.push_str("</svg>\n");
    c.out
}
