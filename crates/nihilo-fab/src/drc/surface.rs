//! What lies on the copper: webs of solder mask between pads, and silkscreen that can
//! be read.

use super::factory;
use super::fault::{Fault, Faults, Owner, short};
use super::scene::{Copper, EPS_MM, Scene, What, depth, grid, pad_name, pad_path, shape_gap};
use nihilo_geom::copper::Origin;
use nihilo_geom::surface::{INK_GAP_MM, Ink, Mark, Opening, ink, openings, printed, unprintable};
use nihilo_geom::{Grid, Point, Shape, classes};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;

/// Between an opening of the mask and copper beside it that has to stay covered.
const COVER_MM: f64 = 0.09;
const CELL_MM: f64 = 2.0;

pub fn mask(s: &Scene, out: &mut Faults) {
    let (must, beside_hole) = (factory::web_mm(&s.d.board), factory::line_of_mask_mm(&s.d.board));
    for layer in Face::ALL {
        let all = openings(s.d, s.l, layer);
        let mut grid = Grid::new(CELL_MM);
        for (i, o) in all.iter().enumerate() {
            for k in grid.near(&o.shape.bounds().grown(must)) {
                web(s, layer, &all[k], o, must, out);
            }
            assert_eq!(grid.insert(o.shape.bounds()), i);
        }
        for v in &s.l.vias {
            let hole = Shape::disc((v.x_mm, v.y_mm), v.drill_mm);
            for i in grid.near(&hole.bounds().grown(beside_hole)) {
                open_via(s, layer, &all[i], (v, &hole), beside_hole, out);
            }
        }
        for c in s.copper[s.d.board.copper(layer).index()].iter().filter(|c| !matches!(c.what, What::Pad(..))) {
            for i in grid.near(&c.bounds.grown(COVER_MM)) {
                uncovered(s, layer, &all[i], c, out);
            }
        }
    }
}

/// The pad with copper on this side that an opening belongs to.
fn pad_of(s: &Scene, o: &Opening, layer: Face) -> Option<(PartId, usize)> {
    let Origin::Pad(part, i) = o.origin else { return None };
    let pad = &s.d.footprint(part).pads[i];
    s.l.placement(part).filter(|p| p.pad_faces(pad).contains(&layer)).map(|_| (part, i))
}

fn web(s: &Scene, layer: Face, a: &Opening, b: &Opening, must: f64, out: &mut Faults) {
    // Between other openings nothing can be bridged by solder.
    let (Some(p), Some(q)) = (pad_of(s, a, layer), pad_of(s, b, layer)) else { return };
    let pin = |(part, i): (PartId, usize)| {
        let pad = &s.d.footprint(part).pads[i];
        (s.d.pad_net(part, pad), s.d.pad_pin(part, pad))
    };
    let (x, y) = (pin(p), pin(q));
    if (x.0.is_some() && x.0 == y.0) || (x.1.is_some() && x.1 == y.1) {
        return;
    }
    let Some(gap) = shape_gap(&a.shape, &b.shape, must - EPS_MM) else { return };
    // Where the pads themselves are too close, that is the fault.
    let r = &s.d.board.rules;
    if gap.mm + 2.0 * r.mask_margin_mm < r.clearance_mm - EPS_MM {
        return;
    }
    let (one, other) = (pad_name(s.d, p.0, p.1), pad_name(s.d, q.0, q.1));
    out.add(Fault {
        code: "F018",
        rule: "web",
        owners: vec![Owner::Part(p.0), Owner::Part(q.0)],
        text: match gap.mm < EPS_MM {
            true => format!("no solder mask is left between {one} and {other}"),
            false => format!("{} mm of solder mask are left between {one} and {other}", short(gap.mm)),
        },
        at: gap.at,
        layer: Some(layer.into()),
        mm: Some((gap.mm, must)),
        help: match (p.0 == q.0, r.mask_margin_mm > 0.0) {
            (_, true) => "make `mask-margin` smaller, or move the parts apart; solder would flow from pad to pad".into(),
            (true, _) => "choose another package; colours but white and black and copper of 35 um allow finer webs".into(),
            (false, _) => format!("move the parts {} mm apart; solder would flow from pad to pad", short(must - gap.mm)),
        },
        subject: vec![pad_path(s.d, p.0, p.1), pad_path(s.d, q.0, q.1)],
    });
}

/// Vias stay covered: solder that runs into the hole is missing at the pad. Only the pad
/// below a chip has solder to spare for narrow holes. Pads of other nets and pads with a
/// hole keep a larger distance anyway.
fn open_via(s: &Scene, layer: Face, o: &Opening, (v, hole): (&Via, &Shape), must: f64, out: &mut Faults) {
    let Some((part, i)) = pad_of(s, o, layer) else { return };
    let pad = &s.d.footprint(part).pads[i];
    if pad.kind != PadKind::Smd || s.d.pad_net(part, pad) != Some(v.net) {
        return;
    }
    // Some packages draw each window for paste as a pad of its own on the large one of the same number.
    let mut alike = s.d.footprint(part).pads.iter().filter(|p| p.num == pad.num);
    if v.drill_mm < THERMAL_DRILL_MM + EPS_MM && alike.any(|p| classes::takes_vias(s.d, part, p)) {
        return;
    }
    let Some(gap) = shape_gap(hole, &o.shape, must - EPS_MM) else { return };
    let (net, name) = (s.d.nets[v.net].name.clone(), pad_name(s.d, part, i));
    out.add(Fault {
        code: "F018",
        rule: "via",
        owners: vec![Owner::Wires(v.net), Owner::Part(part)],
        text: match gap.mm < EPS_MM {
            true => format!("a via of {net} opens into {name}"),
            false => format!("{} mm of solder mask are left between the hole of a via of {net} and {name}", short(gap.mm)),
        },
        at: if gap.mm < EPS_MM { (v.x_mm, v.y_mm) } else { gap.at },
        layer: Some(layer.into()),
        mm: Some((gap.mm, must)),
        help: "put the via beside the pad and lead a track to it; solder would run into the hole".into(),
        subject: vec![pad_path(s.d, part, i), net],
    });
}

/// Copper beside a pad has to stay under the mask, or solder flows onto it.
fn uncovered(s: &Scene, layer: Face, o: &Opening, c: &Copper, out: &mut Faults) {
    let r = &s.d.board.rules;
    let own = match o.origin {
        Origin::Pad(part, i) => s.d.pad_net(part, &s.d.footprint(part).pads[i]),
        _ => None,
    };
    if own.is_some() && own == c.net {
        return;
    }
    let Some(gap) = c.gap_to(&o.shape, COVER_MM - EPS_MM) else { return };
    // Where the copper is too close to the pad or to the hole itself, that is the fault.
    let pad = pad_of(s, o, layer);
    let (margin, keep) = if pad.is_some() { (r.mask_margin_mm, r.clearance_mm) } else { (gap_around_hole(s, o), r.hole_clearance_mm) };
    if gap.mm + margin < keep - EPS_MM {
        return;
    }
    let what = match pad {
        Some((part, i)) => pad_name(s.d, part, i),
        None => "an unplated hole".into(),
    };
    out.add(Fault {
        code: "F018",
        rule: "cover",
        owners: vec![s.owner(c), pad.map_or(Owner::Edge, |p| Owner::Part(p.0))],
        text: match gap.mm < EPS_MM {
            true => format!("the opening of the solder mask around {what} uncovers {}", s.name(c)),
            false => format!("the opening of the solder mask around {what} is {} mm from {}", short(gap.mm), s.name(c)),
        },
        at: gap.at,
        layer: Some(layer.into()),
        mm: Some((gap.mm, COVER_MM)),
        help: "make `mask-margin` smaller or `clearance` larger".into(),
        subject: s.subject(c),
    });
}

/// By how much an opening is larger than the unplated hole in it.
fn gap_around_hole(s: &Scene, o: &Opening) -> f64 {
    let hole = s.holes.iter().find(|h| h.origin == o.origin).map(|h| h.shape.bounds());
    hole.map_or(0.0, |h| h.min.0 - o.shape.bounds().min.0)
}

pub fn silk(s: &Scene, out: &mut Faults) {
    sizes(s, out);
    for layer in Face::ALL {
        let all = ink(s.d, s.l, layer);
        let left = printed(s.d, s.l, layer);
        let openings = unprintable(s.d, s.l, layer);
        dots(s, layer, &all, &openings, out);
        cut(s, layer, &all, &left, &openings, out);
        crossed(s, &all, out);
    }
}

fn sizes(s: &Scene, out: &mut Faults) {
    let (r, limit) = (&s.d.board.rules, DesignRules::LIMIT);
    let must = r.silk_width_mm;
    for p in &s.l.placements {
        let thin = s.d.footprint(p.part).silk.iter().filter(|x| x.width_mm < must - EPS_MM);
        let Some(line) = thin.min_by(|a, b| a.width_mm.total_cmp(&b.width_mm)) else { continue };
        let path = s.d.parts[p.part].path.clone();
        out.add(Fault {
            code: "F019",
            rule: "line",
            owners: vec![Owner::Part(p.part)],
            text: format!("a printed line of {path} is {} mm wide", short(line.width_mm)),
            at: p.apply(line.from),
            layer: Some(p.face.into()),
            mm: Some((line.width_mm, must)),
            help: "make the line wider in the package".into(),
            subject: vec![path],
        });
    }
    let small =
        [("letters are", r.silk_text_mm, limit.silk_text_mm, "high"), ("strokes of letters are", must, limit.silk_width_mm, "wide")];
    for (i, t) in s.l.texts.iter().enumerate() {
        let Some((what, is, must, way)) = small.into_iter().find(|x| x.1 < x.2 - EPS_MM) else { break };
        out.add(Fault {
            code: "F019",
            rule: "size",
            owners: vec![Owner::Text(i)],
            text: format!("{what} {} mm {way} in {:?}", short(is), t.text),
            at: (t.x_mm, t.y_mm),
            layer: Some(t.face.into()),
            mm: Some((is, must)),
            help: "raise `silk-text` and `silk-width` in `rules`".into(),
            subject: Vec::new(),
        });
    }
}

/// The dot beside pin 1 is printed whole or not at all: it must not need cutting.
fn dots(s: &Scene, layer: Face, all: &[Ink], openings: &[Opening], out: &mut Faults) {
    let vias: Vec<Shape> = s.l.vias.iter().map(|v| Shape::disc((v.x_mm, v.y_mm), v.drill_mm)).collect();
    for (dot, part) in all.iter().filter_map(|i| if let Mark::Pin1(part) = i.mark { Some((i, part)) } else { None }) {
        let shape = dot.shape();
        let near = openings.iter().filter_map(|o| Some((shape_gap(&shape, &o.shape, INK_GAP_MM - EPS_MM)?, opening_name(s, o))));
        let via_hits = vias.iter().filter_map(|v| Some((shape_gap(&shape, v, INK_GAP_MM - EPS_MM)?, "a via hole".to_string())));
        let rim = depth(&s.d.board, dot.from) - dot.width_mm / 2.0;
        let edge = (rim < INK_GAP_MM - EPS_MM).then(|| (super::scene::Gap { mm: rim, at: dot.from }, "the edge of the board".to_string()));
        let Some((gap, what)) = near.chain(via_hits).chain(edge).min_by(|a, b| a.0.mm.total_cmp(&b.0.mm)) else { continue };
        let path = s.d.parts[part].path.clone();
        out.add(Fault {
            code: "F019",
            rule: "dot",
            owners: vec![Owner::Part(part)],
            text: format!("the dot that marks pin 1 of {path} is {} mm from {what}", short(gap.mm)),
            at: gap.at,
            layer: Some(layer.into()),
            mm: Some((gap.mm, INK_GAP_MM)),
            help: "move the parts apart, or the dot in the package: the factory cuts away what is too close".into(),
            subject: vec![path],
        });
    }
}

fn opening_name(s: &Scene, o: &Opening) -> String {
    match o.origin {
        Origin::Pad(part, i) if s.d.footprint(part).pads[i].kind != PadKind::Npth => pad_name(s.d, part, i),
        Origin::Pad(part, _) => format!("an unplated hole of {}", s.d.parts[part].path),
        Origin::Via(_) => "a via hole".into(),
        Origin::Cutout(_) => "a cut-out".into(),
        Origin::Beyond(_) => "the edge".into(),
        _ => "a screw hole".into(),
    }
}

/// Letters that lose a piece to an opening of the mask or to the edge.
fn cut(s: &Scene, layer: Face, all: &[Ink], left: &[Ink], openings: &[Opening], out: &mut Faults) {
    let length = |ink: &[Ink], i: usize| -> (usize, f64) {
        let own = ink.iter().filter(|x| x.mark == Mark::Text(i));
        own.fold((0, 0.0), |(n, sum), x| (n + 1, sum + (x.to.0 - x.from.0).hypot_(x.to.1 - x.from.1)))
    };
    for (i, t) in s.l.texts.iter().enumerate().filter(|(_, t)| t.face == layer) {
        let (whole, rest) = (length(all, i), length(left, i));
        if whole.0 == rest.0 && whole.1 - rest.1 < EPS_MM {
            continue;
        }
        let strokes: Vec<Shape> = all.iter().filter(|x| x.mark == Mark::Text(i)).map(Ink::shape).collect();
        let near = |shape: &Shape| strokes.iter().filter_map(|x| shape_gap(x, shape, INK_GAP_MM)).min_by(|a, b| a.mm.total_cmp(&b.mm));
        let who = openings.iter().filter_map(|o| Some((near(&o.shape)?, opening_name(s, o)))).min_by(|a, b| a.0.mm.total_cmp(&b.0.mm));
        let (at, who) = who.map_or(((t.x_mm, t.y_mm), "the edge of the board".into()), |(gap, name)| (gap.at, name));
        out.add(text_fault(s, i, "cut", format!("{:?} is cut by {who}", t.text), at));
    }
}

fn text_fault(s: &Scene, i: usize, rule: &'static str, text: String, at: Point) -> Fault {
    let t = &s.l.texts[i];
    let help = "print it somewhere else; nobody can read it there".to_string();
    Fault { code: "F019", rule, owners: vec![Owner::Text(i)], text, at, layer: Some(t.face.into()), mm: None, help, subject: Vec::new() }
}

/// Letters over each other, over lines of a part, or over the dot beside pin 1.
fn crossed(s: &Scene, all: &[Ink], out: &mut Faults) {
    let grid = grid(all.iter().map(|x| x.shape().bounds()));
    let mut told: Vec<(Mark, Mark)> = Vec::new();
    for x in all {
        let Mark::Text(i) = x.mark else { continue };
        let shape = x.shape();
        for y in grid.near(&shape.bounds()).into_iter().map(|k| &all[k]) {
            // Of two texts the first tells.
            let first = !matches!(y.mark, Mark::Text(k) if k <= i);
            if !first || told.contains(&(x.mark, y.mark)) || shape.distance(&y.shape()) > EPS_MM {
                continue;
            }
            told.push((x.mark, y.mark));
            let what = match y.mark {
                Mark::Text(k) => format!("{:?}", s.l.texts[k].text),
                Mark::Line(part, _) => format!("a line of {}", s.d.parts[part].path),
                Mark::Pin1(part) => format!("the dot that marks pin 1 of {}", s.d.parts[part].path),
            };
            let at = shape_gap(&shape, &y.shape(), 1.0).map_or(x.from, |g| g.at);
            out.add(text_fault(s, i, "crossed", format!("{:?} is printed over {what}", s.l.texts[i].text), at));
        }
    }
}
