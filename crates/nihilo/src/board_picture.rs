//! A picture of the finished board, as it will come from the factory: for an
//! agent that wants to look at what it made, and for the report.

use nihilo_geom::surface::{openings, printed};
use nihilo_geom::{Shape, bounds, copper, edges, place};
use nihilo_ir::*;
use std::collections::BTreeMap;

/// White rim of the picture.
pub const MARGIN_MM: f64 = 1.0;
/// Lines of samples per pixel.
const FINE: usize = 4;

pub type Rgb = [f32; 3];

struct Canvas {
    width: usize,
    height: usize,
    /// Linear light would be more exact and nobody would see it.
    pixels: Vec<Rgb>,
}

/// From board coordinates to pixels.
#[derive(Clone, Copy)]
struct View {
    scale: f64,
    board: (f64, f64),
    /// The solder side is seen as if the board were turned over.
    from: Face,
}

impl View {
    fn at(&self, p: (f64, f64)) -> (f64, f64) {
        let x = if self.from == Face::Bottom { self.board.0 - p.0 } else { p.0 };
        ((x + MARGIN_MM) * self.scale, (self.board.1 - p.1 + MARGIN_MM) * self.scale)
    }
}

impl Canvas {
    /// Lays a colour over an area, given by polygons that do not overlap.
    fn fill(&mut self, view: &View, area: &[Polygon], colour: Rgb, opacity: f32) {
        let Some(b) = bounds(area) else { return };
        let (p, q) = (view.at(b.min), view.at(b.max));
        // Every pixel that is touched between two places.
        let touched = |a: f64, b: f64, all: usize| (a.min(b).floor().max(0.0) as usize)..(a.max(b).ceil().max(0.0) as usize).min(all);
        let (rows, columns) = (touched(p.1, q.1, self.height), touched(p.0, q.0, self.width));
        if rows.is_empty() || columns.is_empty() {
            return;
        }
        // Where the outline crosses the middle of each line of samples.
        let lines = rows.len() * FINE;
        let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); lines];
        let place = |line: usize| rows.start as f64 + (line as f64 + 0.5) / FINE as f64;
        for (a, b) in edges(area) {
            let (a, b) = (view.at(a), view.at(b));
            let (a, b) = if a.1 <= b.1 { (a, b) } else { (b, a) };
            let first = ((a.1 - rows.start as f64) * FINE as f64 - 0.5).ceil().max(0.0) as usize;
            for (line, crossing) in crossings.iter_mut().enumerate().skip(first).take_while(|(line, _)| place(*line) < b.1) {
                crossing.push(a.0 + (b.0 - a.0) * (place(line) - a.1) / (b.1 - a.1));
            }
        }
        let (left, right) = (columns.start as f64, columns.end as f64);
        let mut cover = vec![0.0f32; columns.len()];
        for (i, y) in rows.enumerate() {
            cover.fill(0.0);
            for crossing in &mut crossings[i * FINE..(i + 1) * FINE] {
                crossing.sort_by(f64::total_cmp);
                for [from, to] in crossing.as_chunks().0 {
                    let (from, to) = (from.clamp(left, right), to.clamp(left, right));
                    for x in (from as usize)..(to.ceil() as usize) {
                        let part = (to.min(x as f64 + 1.0) - from.max(x as f64)).max(0.0);
                        cover[x - columns.start] += part as f32 / FINE as f32;
                    }
                }
            }
            for (pixel, c) in self.pixels[y * self.width..][columns.clone()].iter_mut().zip(&cover) {
                let c = (c * opacity).min(1.0);
                for (value, new) in pixel.iter_mut().zip(colour) {
                    *value += (new - *value) * c;
                }
            }
        }
    }

    fn bare(&mut self, view: &View, b: &BoardSpec, colour: Rgb) {
        match b.outline.is_empty() {
            true => self.shapes(view, [place::outline(b, 0.0)], colour),
            false => self.fill(view, &[nihilo_geom::edge::polygon(b)], colour, 1.0),
        }
    }

    fn shapes(&mut self, view: &View, shapes: impl IntoIterator<Item = Shape>, colour: Rgb) {
        for s in shapes {
            self.fill(view, &[s.polygon(0.2 / view.scale).into()], colour, 1.0);
        }
    }
}

/// Mask over bare board, mask over copper, ink.
fn colours(mask: &str) -> (Rgb, Rgb, Rgb) {
    let rgb = |r: u8, g: u8, b: u8| [r, g, b].map(|v| f32::from(v) / 255.0);
    let white = rgb(240, 240, 235);
    match mask {
        "red" => (rgb(150, 20, 25), rgb(185, 40, 40), white),
        "yellow" => (rgb(200, 165, 20), rgb(225, 190, 50), white),
        "blue" => (rgb(15, 45, 120), rgb(30, 70, 160), white),
        "purple" => (rgb(65, 25, 90), rgb(90, 45, 120), white),
        "black" => (rgb(25, 25, 28), rgb(48, 48, 52), white),
        "white" => (rgb(225, 225, 222), rgb(238, 238, 236), rgb(30, 30, 30)),
        _ => (rgb(10, 75, 40), rgb(25, 110, 60), white),
    }
}

/// What covers the pads.
pub fn metal(b: &BoardSpec) -> Rgb {
    if b.finish == Finish::Enig { [0.85, 0.7, 0.35] } else { [0.78, 0.78, 0.8] }
}

/// Nothing on a board has this colour.
const PART: Rgb = [1.0, 0.6, 0.15];
const PART_LINE_MM: f64 = 0.12;

/// Outlines of the bodies that stand on this side.
fn bodies(d: &Design, l: &Layout, side: Face) -> Vec<Shape> {
    let mut lines = Vec::new();
    for p in l.placements.iter().filter(|p| p.face == side && !d.is_flat(p.part)) {
        let b = d.body(p.part);
        let ((w, h, _), (x, y, _)) = (b.size_mm, b.offset_mm);
        let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(i, j)| p.apply((x + i * w, y + j * h)));
        lines.extend((0..4).filter(|_| w > 0.0 && h > 0.0).map(|i| Shape::stroke(corners[i], corners[(i + 1) % 4], PART_LINE_MM)));
    }
    lines
}

/// One side of the board as a PNG file, `scale` pixels per millimetre; with `parts` also
/// where their bodies will be.
pub fn board(d: &Design, l: &Layout, side: Face, scale: f64, parts: bool) -> Vec<u8> {
    let (view, mut c) = canvas(d, side, scale);
    let (bare, over_copper, ink) = colours(&d.board.color);

    c.bare(&view, &d.board, bare);
    let layer = d.board.copper(side);
    let pieces = copper::pieces(d, l, layer);
    c.shapes(&view, pieces.iter().map(|p| p.shape.clone()), over_copper);
    for p in l.pours.iter().filter(|p| p.layer == layer) {
        c.fill(&view, &p.polygons, over_copper, 1.0);
    }
    // Copper shows where the mask is open, bare board elsewhere in the opening.
    let open: Vec<Polygon> = openings(d, l, side).iter().map(|o| o.shape.polygon(0.01).into()).collect();
    c.fill(&view, &nihilo_geom::union(&open, &[]), [0.75, 0.7, 0.5], 1.0);
    let copper: Vec<Polygon> = pieces.iter().map(|p| p.shape.polygon(0.01).into()).collect();
    let copper =
        nihilo_geom::union(&copper, &l.pours.iter().filter(|p| p.layer == layer).flat_map(|p| p.polygons.clone()).collect::<Vec<_>>());
    c.fill(&view, &nihilo_geom::intersect(&copper, &open), metal(&d.board), 1.0);
    c.shapes(&view, printed(d, l, side).iter().map(|i| i.shape()), ink);
    c.shapes(&view, holes(d, l), [0.15; 3]);
    if parts {
        c.shapes(&view, bodies(d, l, side), PART);
    }

    c.png()
}

fn holes(d: &Design, l: &Layout) -> impl Iterator<Item = Shape> {
    copper::holes(d, l).into_iter().filter(|h| !matches!(h.origin, copper::Origin::Beyond(_))).map(|h| h.shape)
}

/// Bare laminate, and copper before anything covers it.
const LAMINATE: Rgb = [0.86, 0.82, 0.66];
const COPPER: Rgb = [0.72, 0.45, 0.2];

/// A layer of copper inside of the board, seen from the component side.
pub fn inside(d: &Design, l: &Layout, layer: Copper, scale: f64) -> Vec<u8> {
    let (view, mut c) = canvas(d, Face::Top, scale);
    c.bare(&view, &d.board, LAMINATE);
    c.shapes(&view, copper::pieces(d, l, layer).into_iter().map(|p| p.shape), COPPER);
    for p in l.pours.iter().filter(|p| p.layer == layer) {
        c.fill(&view, &p.polygons, COPPER, 1.0);
    }
    c.shapes(&view, holes(d, l), [0.15; 3]);
    c.png()
}

impl Canvas {
    fn png(self) -> Vec<u8> {
        encode(self.width, self.height, &self.pixels)
    }
}

/// A PNG file of these pixels, row by row from the top.
pub fn encode(width: usize, height: usize, pixels: &[Rgb]) -> Vec<u8> {
    let bytes: Vec<u8> = pixels.iter().flatten().map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8).collect();
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, width as u32, height as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    // Writing to memory does not fail.
    let mut writer = e.write_header().expect("a valid header");
    writer.write_image_data(&bytes).expect("as many pixels as announced");
    writer.finish().expect("the end of the file");
    out
}

/// The same for a drawing of few colours, a third as large: the 256 that it has most of, and for each other the nearest of them.
pub fn encode_drawing(width: usize, height: usize, pixels: &[Rgb]) -> Vec<u8> {
    let all: Vec<[u8; 3]> = pixels.iter().map(|p| p.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)).collect();
    let mut count: BTreeMap<[u8; 3], usize> = BTreeMap::new();
    all.iter().for_each(|c| *count.entry(*c).or_default() += 1);
    let mut colours: Vec<([u8; 3], usize)> = count.iter().map(|(c, n)| (*c, *n)).collect();
    // The sort keeps the order of those that are there as often.
    colours.sort_by_key(|c| std::cmp::Reverse(c.1));
    colours.truncate(256);
    let far = |a: &[u8; 3], b: &[u8; 3]| (0..3).map(|i| (i32::from(a[i]) - i32::from(b[i])).pow(2)).sum::<i32>();
    let nearest = |c: &[u8; 3]| (0..colours.len()).min_by_key(|i| far(c, &colours[*i].0)).unwrap_or(0) as u8;
    let place: BTreeMap<[u8; 3], u8> = count.keys().map(|c| (*c, nearest(c))).collect();
    let which: Vec<u8> = all.iter().map(|c| place[c]).collect();
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, width as u32, height as u32);
    e.set_color(png::ColorType::Indexed);
    e.set_depth(png::BitDepth::Eight);
    e.set_palette(colours.iter().flat_map(|c| c.0).collect::<Vec<u8>>());
    e.set_compression(png::Compression::High);
    // Writing to memory does not fail.
    let mut writer = e.write_header().expect("a valid header");
    writer.write_image_data(&which).expect("as many pixels as announced");
    writer.finish().expect("the end of the file");
    out
}

fn canvas(d: &Design, from: Face, scale: f64) -> (View, Canvas) {
    let view = View { scale, board: (d.board.width_mm, d.board.height_mm), from };
    let size = |mm: f64| ((mm + 2.0 * MARGIN_MM) * scale).ceil() as usize;
    let (width, height) = (size(d.board.width_mm), size(d.board.height_mm));
    (view, Canvas { width, height, pixels: vec![[1.0; 3]; width * height] })
}

/// Where a point of the board is in the picture of this side, as a share of its width and of its height from above.
pub fn share(d: &Design, side: Face, p: (f64, f64)) -> (f64, f64) {
    let view = View { scale: 1.0, board: (d.board.width_mm, d.board.height_mm), from: side };
    let (x, y) = view.at(p);
    (x / (d.board.width_mm + 2.0 * MARGIN_MM), y / (d.board.height_mm + 2.0 * MARGIN_MM))
}

/// As many pixels per millimetre as make a picture of about `pixels` in width.
pub fn scale_for(d: &Design, pixels: f64) -> f64 {
    let long = d.board.width_mm.max(d.board.height_mm) + 2.0 * MARGIN_MM;
    (pixels / long).clamp(4.0, 60.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    fn read(png: &[u8]) -> (usize, usize, Vec<u8>) {
        let mut r = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
        let mut data = vec![0; r.output_buffer_size().unwrap()];
        let info = r.next_frame(&mut data).unwrap();
        (info.width as usize, info.height as usize, data)
    }

    /// Copper, mask, ink and holes are where they belong, on both sides.
    #[test]
    fn pixels_of_a_small_board() {
        let source = "use connector/header, passive
            device T {
                net V 3.3V
                net GND ground
                link: Header4
                link.P1 -- GND
                link.P4 -- V
                V -- r: Res(1k) -- GND
                board { size 30mm x 20mm; corner 2mm }
            }";
        let mut project = Project::detached();
        project.overlay.insert("hw/main.nhl".into(), source.into());
        let d = compile(&project).design.unwrap();
        let v = d.net_by_name("V").unwrap();
        let at = |path: &str, x_mm, y_mm, layer| Placement { part: d.part_by_path(path).unwrap(), x_mm, y_mm, rot_deg: 0.0, face: layer };
        let mut placements = vec![at("link", 8.0, 10.0, Face::Top), at("r", 22.0, 10.0, Face::Bottom)];
        placements.sort_by_key(|p| p.part);
        let square = Polygon::from(vec![(15.0, 2.0), (28.0, 2.0), (28.0, 6.0), (15.0, 6.0)]);
        let l = Layout {
            placements,
            tracks: vec![Track { net: v, layer: Copper(0), width_mm: 1.0, from: (15.0, 15.0), to: (25.0, 15.0) }],
            pours: vec![Pour { net: v, layer: Copper(1), polygons: vec![square] }],
            ..Layout::default()
        };
        let [top, bottom] = [Face::Top, Face::Bottom].map(|side| read(&board(&d, &l, side, 10.0, false)));
        assert_eq!((top.0, top.1), (320, 220));
        let pixel = |side: &(usize, usize, Vec<u8>), x_mm: f64, y_mm: f64| {
            let (x, y) = (((x_mm + 1.0) * 10.0) as usize, ((21.0 - y_mm) * 10.0) as usize);
            let at = 3 * (y * side.0 + x);
            [side.2[at], side.2[at + 1], side.2[at + 2]]
        };
        let (bare, over) = ([10, 75, 40], [25, 110, 60]);
        assert_eq!(pixel(&top, -0.5, 10.0), [255; 3]);
        assert_eq!(pixel(&top, 0.1, 0.1), [255; 3], "a round corner");
        assert_eq!(pixel(&top, 20.0, 15.0), over);
        assert_eq!(pixel(&top, 20.0, 14.0), bare);
        assert_eq!(pixel(&top, 20.0, 4.0), bare);
        // From below everything is the other way round.
        assert_eq!(pixel(&bottom, 30.0 - 20.0, 4.0), over);
        assert_eq!(pixel(&bottom, 30.0 - 10.0, 4.0), bare);
        let pads = d.footprint(d.part_by_path("r").unwrap()).pads.iter().map(|p| p.x);
        for x in pads {
            assert_eq!(pixel(&bottom, 30.0 - (22.0 - x), 10.0), [199, 199, 204], "tin on a pad");
        }
        let hole = d.footprint(d.part_by_path("link").unwrap()).pads[0].clone();
        assert_eq!(pixel(&top, 8.0 + hole.x, 10.0 + hole.y), [38; 3]);
        assert_eq!(pixel(&bottom, 30.0 - (8.0 + hole.x), 10.0 + hole.y), [38; 3]);

        // Inside there is copper where it is drawn, and no mask.
        let mut thick = d.clone();
        thick.board.layers = 4;
        let l = Layout { pours: vec![Pour { layer: Copper(2), ..l.pours[0].clone() }], ..l };
        let [one, two] = [1, 2].map(|c| read(&inside(&thick, &l, Copper(c), 10.0)));
        assert_eq!((pixel(&one, 20.0, 4.0), pixel(&two, 20.0, 4.0)), ([219, 209, 168], [184, 115, 51]));
        assert_eq!(pixel(&one, 8.0 + hole.x, 10.0 + hole.y), [38; 3]);
        let l = Layout { pours: Vec::new(), ..l };

        // With the parts there is a line around the resistor, on its side only.
        let edge = 22.0 + d.def(d.part_by_path("r").unwrap()).body.size_mm.0 / 2.0;
        let [top, bottom] = [Face::Top, Face::Bottom].map(|side| read(&board(&d, &l, side, 20.0, true)));
        let pixel = |side: &(usize, usize, Vec<u8>), x_mm: f64| {
            let at = 3 * (220 * side.0 + ((x_mm + 1.0) * 20.0) as usize);
            [side.2[at], side.2[at + 1], side.2[at + 2]]
        };
        assert_eq!(pixel(&bottom, 30.0 - edge), [255, 153, 38]);
        assert_ne!(pixel(&top, edge), [255, 153, 38]);
    }
}
