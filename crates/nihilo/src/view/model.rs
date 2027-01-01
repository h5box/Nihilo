//! The device as triangles: board, parts, printed parts and screws, each in its
//! place. The page only turns, lights and opens it.

use super::pack::Numbers;
use super::shapes::{Palette, Shape, Stuff, rgb, shape};
use crate::board_picture;
use nihilo_geom::exact::{Area, circle, polygon, rounded_rect};
use nihilo_geom::{contains, copper};
use nihilo_ir::*;
use nihilo_mech::{Enclosure, Mesh, Solid};
use serde::Serialize;
use std::collections::BTreeMap;

/// Coordinates are whole multiples of this.
const STEP_MM: f64 = 0.002;
/// Smaller holes are only painted on the board.
const SMALLEST_HOLE_MM: f64 = 0.5;
/// How far the flat sides of a round hole may be from the circle.
const ROUND_MM: f64 = 0.02;
/// Width of the pictures of the board.
const PICTURE_PIXELS: f64 = 2048.0;

#[derive(Clone, Debug, Serialize)]
pub struct Model {
    pub board: Board,
    pub stuffs: Vec<Stuff>,
    pub meshes: Vec<MeshText>,
    pub items: Vec<Item>,
    pub copper: Copper,
}

/// The copper by nets, for whoever wants to see one of them. Millimetres, to a hundredth.
#[derive(Clone, Debug, Serialize)]
pub struct Copper {
    pub nets: Vec<String>,
    /// Net, layer from the component side, width, from, to.
    pub tracks: Vec<(NetId, usize, f64, f64, f64, f64, f64)>,
    /// Net, place, diameter.
    pub vias: Vec<(NetId, f64, f64, f64)>,
    /// Net, side (0 above, 1 below, 2 both), place, size, degrees.
    pub pads: Vec<(NetId, u8, f64, f64, f64, f64, f64)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Board {
    pub width: f64,
    pub height: f64,
    pub thickness: f64,
    pub layers: u8,
    pub corner: f64,
    /// Pictures of both sides as `data:` addresses, the lower one as if the board
    /// were turned over. Both show a white margin around the board.
    pub top: String,
    pub bottom: String,
    pub margin: f64,
    pub pixels_per_mm: f64,
    /// Colour of what covers the pads: it reflects like metal.
    pub metal: [u8; 3],
}

/// Triangles as text: first the points, then the corners, both as steps from the
/// one before.
#[derive(Clone, Debug, Serialize)]
pub struct MeshText {
    pub points: usize,
    pub step: f64,
    pub data: String,
    /// `(how many triangles, their surface)`, in order.
    pub runs: Vec<(usize, u8)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Board,
    Part,
    Lid,
    Base,
    Plunger,
    Screw,
    /// A `solid` that an assembly puts beside the device, or a screw in it.
    Solid,
}

/// Something beside the device, in the axes of its board.
#[derive(Clone, Debug)]
pub struct Around {
    pub mesh: Mesh,
    pub metal: bool,
    /// `#rrggbb`, if its source says one.
    pub colour: Option<String>,
    /// Its name, if it has more triangles than these.
    pub coarse: Option<String>,
    /// How far it goes when a picture takes the device apart, see src/apart.rs. None: nobody knows.
    pub out: Option<Vec<[f64; 3]>>,
}

/// What an assembly with the device in it says for the page.
#[derive(Clone, Debug, Default)]
pub struct Beside {
    pub solids: Vec<Around>,
    /// How far `base`, `lid`, `buttons` and `screws` of the device go away from its board, as [`Around::out`]. One that is not there goes as the page
    /// has it.
    pub pieces: BTreeMap<String, Vec<[f64; 3]>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub kind: Kind,
    pub mesh: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<PartId>,
    /// Where the origin of the mesh goes and which way its x and y point; `up` is
    /// -1 for what hangs below the board.
    pub at: [f64; 3],
    pub x: [f64; 2],
    pub y: [f64; 2],
    pub up: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out: Option<Vec<[f64; 3]>>,
}

pub fn model(d: &Design, l: &Layout, e: Option<&Enclosure>, beside: &Beside) -> Model {
    let mut stuffs = Palette::default();
    let mut meshes = Vec::new();
    let mut items = Vec::new();
    let mut add = |s: &Shape| {
        meshes.push(text(s));
        meshes.len() - 1
    };
    let way = |piece: &str| beside.pieces.get(piece).cloned();
    let still = |kind, mesh| Item { kind, mesh, part: None, at: [0.0; 3], x: [1.0, 0.0], y: [0.0, 1.0], up: 1.0, out: None };

    // Stuff 0 is the board: its faces take their colour from the pictures.
    let side = stuffs.add(Stuff { rgb: [176, 160, 104], metal: 0.0, rough: 0.7, glows: false });
    let mut s = Shape::default();
    s.mesh(&board(d, l).mesh(), side);
    items.push(still(Kind::Board, add(&s)));

    // Parts of the same type and shape share their triangles.
    let mut known: Vec<(Shape, usize)> = Vec::new();
    for p in &l.placements {
        let s = shape(d, p.part, &mut stuffs);
        let mesh = match known.iter().find(|(k, _)| *k == s) {
            Some((_, mesh)) => *mesh,
            None => {
                let mesh = add(&s);
                known.push((s, mesh));
                mesh
            }
        };
        items.push(placed(d, p, mesh));
    }

    if let Some(e) = e {
        let mut printed = |solid: &Solid, kind| {
            let stuff = stuffs.plastic(&solid.color);
            let mut s = Shape::default();
            s.mesh(&solid.mesh(), stuff);
            let own = match kind {
                Kind::Base => way("base"),
                // Where nobody puts the buttons, they hang in the lid.
                Kind::Plunger => way("buttons").or_else(|| way("lid")),
                _ => way("lid"),
            };
            let own = if solid.name == "stand" { way("stand") } else { own };
            items.push(Item { out: own, ..still(kind, add(&s)) });
        };
        printed(&e.base, Kind::Base);
        printed(&e.lid, Kind::Lid);
        for p in &e.plungers {
            // A button on the solder side is pressed through the floor.
            printed(p, if below(p) { Kind::Base } else { Kind::Plunger });
        }
        for p in &e.doors {
            printed(p, if in_lid(p) { Kind::Lid } else { Kind::Base });
        }
        if let Some(s) = &e.stand {
            printed(s, Kind::Base);
        }
        let steel = stuffs.add(Stuff { rgb: [120, 122, 128], metal: 1.0, rough: 0.35, glows: false });
        let screws: Vec<Item> = screws(&d.board.holes, e)
            .into_iter()
            .map(|s| {
                let mut shape = Shape::default();
                shape.mesh(&s.mesh(), steel);
                Item { out: way("screws"), ..still(Kind::Screw, add(&shape)) }
            })
            .collect();
        items.extend(screws);
    }

    for a in &beside.solids {
        let (bare, metal, rough) = if a.metal { ([168, 171, 176], 1.0, 0.45) } else { ([122, 132, 146], 0.0, 0.6) };
        let stuff = stuffs.add(Stuff { rgb: a.colour.as_deref().and_then(rgb).unwrap_or(bare), metal, rough, glows: false });
        let mut s = Shape::default();
        s.mesh(&a.mesh, stuff);
        items.push(Item { out: a.out.clone(), ..still(Kind::Solid, add(&s)) });
    }

    let wrapped = stuffs.add(Stuff { rgb: [92, 104, 122], metal: 0.0, rough: 0.5, glows: false });
    for solid in loose(d) {
        let mut s = Shape::default();
        s.mesh(&solid.mesh(), wrapped);
        items.push(still(Kind::Solid, add(&s)));
    }

    let scale = board_picture::scale_for(d, PICTURE_PIXELS);
    let picture = |side| format!("data:image/png;base64,{}", base64::encode(&board_picture::board(d, l, side, scale, false)));
    let board = Board {
        width: d.board.width_mm,
        height: d.board.height_mm,
        thickness: d.board.thickness_mm,
        layers: d.board.layers,
        corner: d.board.corner_mm,
        top: picture(Face::Top),
        bottom: picture(Face::Bottom),
        margin: board_picture::MARGIN_MM,
        pixels_per_mm: scale,
        metal: board_picture::metal(&d.board).map(|v| (v * 255.0).round() as u8),
    };
    Model { board, stuffs: stuffs.0, meshes, items, copper: by_net(d, l) }
}

fn by_net(d: &Design, l: &Layout) -> Copper {
    let mm = |x: f64| (x * 100.0).round() / 100.0;
    let pads = l.placements.iter().flat_map(|p| {
        let below = p.face == Face::Bottom;
        p.pads(d.footprint(p.part)).filter_map(move |(pad, (x, y), turn)| {
            let net = d.pad_net(p.part, pad)?;
            let side = if pad.drill.is_some() { 2 } else { u8::from(below) };
            Some((net, side, mm(x), mm(y), mm(pad.w), mm(pad.h), turn))
        })
    });
    Copper {
        nets: d.nets.iter().map(|n| n.name.clone()).collect(),
        tracks: (l.tracks.iter())
            .map(|t| (t.net, t.layer.index(), mm(t.width_mm), mm(t.from.0), mm(t.from.1), mm(t.to.0), mm(t.to.1)))
            .collect(),
        vias: l.vias.iter().map(|v| (v.net, mm(v.x_mm), mm(v.y_mm), mm(v.diameter_mm))).collect(),
        pads: pads.collect(),
    }
}

fn placed(d: &Design, p: &Placement, mesh: usize) -> Item {
    let (o, x, y) = (p.apply((0.0, 0.0)), p.apply((1.0, 0.0)), p.apply((0.0, 1.0)));
    let below = p.face == Face::Bottom;
    Item {
        out: None,
        kind: Kind::Part,
        mesh,
        part: Some(p.part),
        at: [o.0, o.1, if below { -d.board.thickness_mm } else { 0.0 }],
        x: [x.0 - o.0, x.1 - o.1],
        y: [y.0 - o.0, y.1 - o.1],
        up: if below { -1.0 } else { 1.0 },
    }
}

/// What lies over the board.
pub fn loose(d: &Design) -> Vec<Solid> {
    let one = |l: &LooseBody| {
        let mut s = Solid::new(&l.name, "");
        let (low, high) = nihilo_geom::place::standing(l.side, d.board.thickness_mm, (l.above_mm, l.top_mm()));
        s.add(low, high, &[polygon(&l.corners())]);
        s
    };
    d.board.bodies.iter().map(one).collect()
}

/// The plate with all holes one can see through.
pub fn board(d: &Design, l: &Layout) -> Solid {
    let b = &d.board;
    let mut s = Solid::new("board", "");
    let whole = match b.outline.is_empty() {
        true => rounded_rect((0.0, 0.0), (b.width_mm, b.height_mm), b.corner_mm),
        false => Area { outer: nihilo_geom::edge::ring(b), holes: Vec::new() },
    };
    s.add(-b.thickness_mm, 0.0, &[whole]);
    let large = |h: &copper::Hole| {
        if matches!(h.origin, copper::Origin::Beyond(_)) {
            return false;
        }
        let r = h.shape.bounds();
        (r.max.0 - r.min.0).min(r.max.1 - r.min.1) >= SMALLEST_HOLE_MM
    };
    let holes: Vec<Area> = copper::holes(d, l).iter().filter(|h| large(h)).map(|h| polygon(&h.shape.polygon(ROUND_MM))).collect();
    // One after the other: holes that touch become one.
    let holes = holes.into_iter().fold(Vec::new(), |all, h| nihilo_geom::exact::union(&all, &[h]));
    s.cut(-b.thickness_mm, 0.0, &holes);
    s
}

/// Screws at the holes of the board, their heads where the base lets them sink
/// in.
/// Whether a button is on the solder side: it is pressed through the floor.
pub fn below(plunger: &Solid) -> bool {
    plunger.bounds().is_some_and(|(_, high)| high[2] <= 0.0)
}

/// Whether a door is one of the lid, else of the base.
pub fn in_lid(door: &Solid) -> bool {
    door.name.starts_with("lid")
}

pub fn screws(holes: &[BoardHole], e: &Enclosure) -> Vec<Solid> {
    let radius = e.screws.thread_mm / 2.0;
    let Some((low, _)) = e.base.bounds() else { return Vec::new() };
    let head = 0.9 * e.screws.thread_mm;
    let screw = |h: &BoardHole| {
        let c = (h.x_mm, h.y_mm);
        // The lowest height at which plastic holds the rim of the head, if only on
        // two sides: printers cannot close a hole all round at once.
        let rim = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)].map(|(x, y)| (c.0 + 1.45 * radius * x, c.1 + 1.45 * radius * y));
        let holds = |z: f64| e.base.section(z).iter().any(|a| rim.iter().any(|p| contains(&[Polygon::from(a)], *p)));
        let seat = (0..100).map(|i| low[2] + 0.1 * f64::from(i) + 0.05).find(|z| holds(*z)).unwrap_or(low[2]) - 0.05;
        let mut s = Solid::new("screw", "");
        s.add(seat - 0.6 * head, seat, &[circle(c, 1.9 * radius)]);
        s.cut(seat - 0.6 * head, seat - 0.2 * head, &slot(c, radius));
        s.add(seat, seat + e.screws.length_mm, &[circle(c, 0.96 * radius)]);
        s
    };
    holes.iter().take(e.screws.count as usize).map(screw).collect()
}

/// The cross in the head of a screw.
fn slot(c: (f64, f64), radius: f64) -> Vec<Area> {
    let bar = |w: f64, h: f64| polygon(&[(c.0 - w, c.1 - h), (c.0 + w, c.1 - h), (c.0 + w, c.1 + h), (c.0 - w, c.1 + h)]);
    nihilo_geom::exact::union(&[bar(1.1 * radius, 0.22 * radius)], &[bar(0.22 * radius, 1.1 * radius)])
}

fn text(s: &Shape) -> MeshText {
    let mut n = Numbers::default();
    let mut before = [0i64; 3];
    for p in &s.points {
        for (b, v) in before.iter_mut().zip(p) {
            let v = (f64::from(*v) / STEP_MM).round() as i64;
            n.put_signed(v - *b);
            *b = v;
        }
    }
    let mut faces: Vec<&([u32; 3], u8)> = s.faces.iter().collect();
    faces.sort_by_key(|f| f.1);
    let mut runs: Vec<(usize, u8)> = Vec::new();
    let mut corner = 0i64;
    for (t, stuff) in faces {
        for i in t {
            n.put_signed(i64::from(*i) - corner);
            corner = i64::from(*i);
        }
        match runs.last_mut().filter(|r| r.1 == *stuff) {
            Some(r) => r.0 += 1,
            None => runs.push((1, *stuff)),
        }
    }
    MeshText { points: s.points.len(), step: STEP_MM, data: n.text(), runs }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_mech::Screws;

    #[test]
    fn a_cell_is_drawn_where_it_lies() {
        let source = "use passive\ndevice X {\n net V 3.3V\n net GND ground\n V -- r: Res(1k) -- GND\n board { size 40mm x 30mm; \
                      body \"up\" 20mm x 10mm x 8mm at 15mm 10mm above 3mm; body \"down\" 6mm x 10mm x 2mm at 15mm 10mm rot 90deg below 1mm }\n}\n";
        let mut p = nihilo_lang::Project::detached();
        p.overlay.insert(p.manifest.device.hardware.clone(), source.into());
        let d = nihilo_lang::compile(&p).design.unwrap();
        let bounds: Vec<_> = loose(&d).iter().map(|s| s.bounds().unwrap()).collect();
        let close = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(close(bounds[0].0, [5.0, 5.0, 3.0]) && close(bounds[0].1, [25.0, 15.0, 11.0]), "{bounds:?}");
        assert!(close(bounds[1].0, [10.0, 7.0, -4.6]) && close(bounds[1].1, [20.0, 13.0, -2.6]), "{bounds:?}");
    }

    /// Above the head the hole narrows to a slot first.
    #[test]
    fn heads_rest_on_the_first_plastic() {
        let c = (4.0, 7.0);
        let mut base = Solid::new("base", "");
        base.add(-6.0, -3.0, &[circle(c, 6.0)]);
        base.cut(-6.0, -4.6, &[circle(c, 2.6)]);
        base.cut(-4.6, -4.3, &[rounded_rect((c.0 - 2.5, c.1 - 1.4), (c.0 + 2.5, c.1 + 1.4), 0.1)]);
        base.cut(-4.3, -3.0, &[circle(c, 1.4)]);
        let screws_of = Screws { count: 1, thread_mm: 2.5, length_mm: 8.0 };
        let e = Enclosure {
            base,
            lid: Solid::new("lid", ""),
            plungers: Vec::new(),
            doors: Vec::new(),
            door_screws: None,
            stand: None,
            screws: screws_of,
            notes: Diags::default(),
        };
        let hole = BoardHole { x_mm: c.0, y_mm: c.1, thread_mm: 2.5, drill_mm: 2.7, keepout_mm: 6.0 };
        let all = screws(&[hole], &e);
        let (low, high) = all[0].bounds().unwrap();
        // Under its head a screw is as long as its name says.
        assert!((high[2] - 8.0 - -4.6).abs() < 0.11, "{high:?}");
        assert!(low[2] > -6.0 && low[2] < -5.6, "{low:?}");
    }
}
