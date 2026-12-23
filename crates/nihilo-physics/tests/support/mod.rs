//! Boards for the tests.
#![allow(dead_code)]

use nihilo_geom::{Shape, copper, distance, grow, intersect, place, subtract, union};
use nihilo_ir::*;
use nihilo_lang::{Project, compile};

/// A single land of the given size, for a current or for heat.
pub fn lug(name: &str, width: f64, height: f64) -> String {
    format!(
        "part {name} {{ class connector; pin 1 P passive; footprint \"{name}\" {{ pad 1 rect {width}mm x {height}mm at 0mm 0mm }}
            body 1mm x 1mm x 1mm }}\n"
    )
}

pub fn design(source: &str) -> Design {
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

pub fn part(d: &Design, path: &str) -> PartId {
    d.part_by_path(path).unwrap_or_else(|| panic!("no part {path}"))
}

pub fn net(d: &Design, name: &str) -> NetId {
    d.net_by_name(name).unwrap_or_else(|| panic!("no net {name}"))
}

pub fn pin(d: &Design, path: &str) -> PinRef {
    let (part_path, name) = path.rsplit_once('.').expect("a pin is `part.PIN`");
    let part = part(d, part_path);
    PinRef { part, pin: d.def(part).pin(name).unwrap_or_else(|| panic!("no pin {path}")) }
}

/// Puts parts on the component side, by path, centre and angle.
pub fn put(d: &Design, l: &mut Layout, parts: &[(&str, f64, f64, f64)]) {
    for (path, x_mm, y_mm, rot_deg) in parts {
        l.placements.push(Placement { part: part(d, path), x_mm: *x_mm, y_mm: *y_mm, rot_deg: *rot_deg, layer: Layer::Top });
    }
    l.placements.sort_by_key(|p| p.part);
}

pub fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Polygon {
    vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)].into()
}

/// The sample as its makers would lay it out: places, tracks and vias of a
/// finished board, by name, so that it survives new parts.
pub fn sentinel() -> (Design, Layout) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");
    let c = compile(&Project::load(std::path::Path::new(dir)).expect("the sample is there"));
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let l = read_layout(&d, include_str!("sentinel.layout"));
    (d, l)
}

pub fn read_layout(d: &Design, text: &str) -> Layout {
    let mut l = Layout::default();
    let layer = |word: &str| if word == "top" { Layer::Top } else { Layer::Bottom };
    for line in text.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        let n = |i: usize| w[i].parse::<f64>().unwrap_or_else(|_| panic!("{line}"));
        match w[0] {
            "place" => {
                let at = Placement { part: part(d, w[1]), x_mm: n(2), y_mm: n(3), rot_deg: n(4), layer: layer(w[5]) };
                l.placements.push(at);
            }
            "track" => {
                let (net, layer) = (net(d, w[1]), layer(w[2]));
                l.tracks.push(Track { net, layer, width_mm: n(3), from: (n(4), n(5)), to: (n(6), n(7)) });
            }
            "via" => l.vias.push(Via { net: net(d, w[1]), x_mm: n(2), y_mm: n(3), drill_mm: n(4), diameter_mm: n(5) }),
            other => panic!("{other}"),
        }
    }
    l.placements.sort_by_key(|p| p.part);
    pour(d, &mut l);
    l
}

/// Fills both sides with ground after the rule of docs/FAB.md.
pub fn pour(d: &Design, l: &mut Layout) {
    l.pours = Layer::ALL.map(|layer| Pour { net: d.ground, layer, polygons: ground(d, l, layer) }).into_iter().collect();
}

fn ground(d: &Design, l: &Layout, layer: Layer) -> Vec<Polygon> {
    const ERROR: f64 = 0.005;
    let r = &d.board.rules;
    let polygon = |s: Shape| Polygon::from(s.polygon(ERROR));
    let (own, foreign): (Vec<_>, Vec<_>) = copper::pieces(d, l, layer).into_iter().partition(|p| p.net == Some(d.ground));
    let through = |p: &&copper::Piece| matches!(p.origin, copper::Origin::Pad(part, i) if d.footprint(part).pads[i].kind == PadKind::Tht);
    let mut keep: Vec<Polygon> = foreign.iter().map(|p| polygon(p.shape.grown(r.clearance_mm))).collect();
    keep.extend(own.iter().filter(through).map(|p| polygon(p.shape.grown(r.clearance_mm))));
    let screws = copper::holes(d, l).into_iter().filter(|h| !h.plated);
    keep.extend(screws.map(|h| polygon(h.shape.grown(r.hole_clearance_mm))));
    keep.extend(d.board.holes.iter().map(|h| polygon(Shape::disc((h.x_mm, h.y_mm), h.keepout_mm))));
    let area = subtract(&[polygon(place::outline(&d.board, r.edge_mm))], &keep);
    let wide_enough = grow(&grow(&area, -r.track_mm / 2.0), r.track_mm / 2.0);
    let spokes: Vec<Polygon> = own
        .iter()
        .filter(through)
        .flat_map(|p| {
            let b = p.shape.bounds();
            let (x, y) = ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0);
            let (w, h) = ((b.max.0 - b.min.0) / 2.0 + 2.0 * r.clearance_mm, (b.max.1 - b.min.1) / 2.0 + 2.0 * r.clearance_mm);
            [((x - w, y), (x + w, y)), ((x, y - h), (x, y + h))].map(|(a, b)| polygon(Shape::stroke(a, b, r.power_track_mm)))
        })
        .collect();
    let foreign: Vec<Polygon> = foreign.iter().map(|p| polygon(p.shape.grown(r.clearance_mm))).collect();
    let all = union(&intersect(&area, &wide_enough), &subtract(&spokes, &foreign));
    // Islands that nothing connects are no use.
    let holds = |p: &Polygon| own.iter().any(|o| distance(std::slice::from_ref(p), &o.shape) == 0.0);
    all.into_iter().filter(holds).collect()
}
