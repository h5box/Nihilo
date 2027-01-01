//! Places without copper: keep-outs of the footprints, the room around screws, and the
//! gaps that areas leave around pads with holes.

use super::fault::{Fault, Faults, Owner, short};
use super::scene::{Copper, EPS_MM, Form, Scene, What, closest, outline, pad_name, pad_path};
use nihilo_geom::{Indexed, Point, Rect, Shape, area, bounds, classes, intersect, place, subtract};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;

/// Room beside a pad inside a keep-out for the track that ends on it, about as wide
/// as the track.
const LEAVE_MM: f64 = 0.2;
/// Overlaps smaller than this are rounding.
const CRUMB_MM2: f64 = 1e-4;
/// Spokes from a pad with a hole to the area around it.
const SPOKES: f64 = 4.0;
/// So many times its width a spoke covers of the rim where it leaves a corner of the pad.
const AT_A_CORNER: f64 = 1.5;

/// Where a track may lie that ends on a pad of the part to which the keep-out belongs:
/// one shape for each such pad. The pads of a sensor reach under it, and a track has to
/// end on them; but it must not go on to the other side.
pub fn ways_out(d: &Design, p: &Placement, k: &Keepout) -> Vec<(usize, Shape)> {
    let area = place::rect(p, &k.area);
    let pads = d.footprint(p.part).pads.iter().enumerate().filter(|(_, x)| x.kind != PadKind::Npth);
    let near = pads.map(|(i, x)| (i, x, place::pad(p, x))).filter(|(_, _, s)| s.distance(&area) == 0.0);
    near.map(|(i, x, s)| (i, s.grown(way(x, &k.area) + LEAVE_MM))).collect()
}

/// The shortest way from a pad to the rim of the area; 0 if it reaches beyond.
fn way(x: &Pad, a: &RectMm) -> f64 {
    let (w, h) = (x.w / 2.0, x.h / 2.0);
    let sides = [x.x - w - a.x0, a.x1 - x.x - w, x.y - h - a.y0, a.y1 - x.y - h];
    sides.into_iter().fold(f64::INFINITY, f64::min).max(0.0)
}

pub fn check(s: &Scene, out: &mut Faults) {
    for p in &s.l.placements {
        for k in &s.d.footprint(p.part).keepouts {
            footprint(s, p, k, out);
        }
        for (i, x) in s.d.footprint(p.part).pads.iter().enumerate().filter(|(_, x)| x.kind == PadKind::Tht) {
            if let Some(net) = s.d.pad_net(p.part, x) {
                gap(s, p, i, net, out);
            }
        }
    }
    for (i, h) in s.d.board.holes.iter().enumerate() {
        screw(s, i, h, out);
    }
}

fn footprint(s: &Scene, p: &Placement, k: &Keepout, out: &mut Faults) {
    let (path, a) = (&s.d.parts[p.part].path, &k.area);
    let whole = place::rect(p, &RectMm { x0: a.x0 + EPS_MM, y0: a.y0 + EPS_MM, x1: a.x1 - EPS_MM, y1: a.y1 - EPS_MM });
    let ways = ways_out(s.d, p, k);
    let own = s.d.board.copper(p.face);
    let layers = s.d.board.coppers().filter(|c| k.means(p.face, s.d.board.face(*c)));
    // A via is on every layer and is told once.
    let copper = layers.flat_map(|layer| s.copper[layer.index()].iter().map(move |c| (layer, c)));
    for (layer, c) in copper.filter(|(layer, c)| *layer == own || !matches!(c.what, What::Via(_))) {
        let kept_out = match c.what {
            // On its own side the courtyard keeps other parts away.
            What::Pad(q, _) => k.through && layer != own && q != p.part,
            What::Track(_) | What::Spot(_) => k.tracks,
            What::Via(_) => k.vias,
            What::Area(..) => k.pour,
        };
        if !kept_out || !touches(c, &whole) {
            continue;
        }
        // Copper that belongs there: the pads of the same net, and the ends of its tracks.
        // Of a track that is too close to a pad this is told, and nothing more beside it.
        let clearance = s.d.board.rules.clearance_mm - EPS_MM;
        let own = |(i, way): &(usize, Shape)| -> Option<Polygon> {
            let x = &s.d.footprint(p.part).pads[*i];
            let (pad, same) = (place::pad(p, x), s.d.pad_net(p.part, x) == c.net);
            let shape = match c.what {
                What::Track(_) if same || c.gap_to(&pad, clearance).is_some() => way.clone(),
                What::Pad(..) | What::Area(..) if same => pad,
                _ => return None,
            };
            Some(shape.polygon(EPS_MM).into())
        };
        let allowed: Vec<Polygon> = ways.iter().filter_map(own).collect();
        let Some(at) = overlap(c, &whole, &allowed) else { continue };
        out.add(Fault {
            code: "F017",
            rule: "footprint",
            owners: vec![s.owner(c), Owner::Part(p.part)],
            text: format!("{} runs into the keep-out of {path}", s.name(c)),
            at,
            layer: Some(s.d.board.copper_name(layer)),
            mm: None,
            help: match k.tracks {
                true => format!("go around; only a track that ends on a pad of {path} may lie beside this pad"),
                false => "go around".into(),
            },
            subject: [vec![path.clone()], s.subject(c)].concat(),
        });
    }
}

fn screw(s: &Scene, i: usize, h: &BoardHole, out: &mut Faults) {
    let head = Shape::disc((h.x_mm, h.y_mm), h.keepout_mm - 2.0 * EPS_MM);
    for layer in s.d.board.coppers() {
        // Pads are in the way as parts are, and vias would be told twice.
        let copper = s.copper[layer.index()].iter().filter(|c| match c.what {
            What::Pad(..) => false,
            What::Via(_) => layer == nihilo_ir::Copper::TOP,
            _ => true,
        });
        for c in copper.filter(|c| touches(c, &head)) {
            let Some(at) = overlap(c, &head, &[]) else { continue };
            out.add(Fault {
                code: "F017",
                rule: "screw",
                owners: vec![s.owner(c), Owner::Screw(i)],
                text: format!("{} runs under the head of the screw at ({}, {})", s.name(c), h.x_mm, h.y_mm),
                at,
                layer: if matches!(c.what, What::Via(_)) { None } else { Some(s.d.board.copper_name(layer)) },
                mm: None,
                help: format!("keep {} mm away from the middle of the screw: its head would scratch through the mask", h.keepout_mm / 2.0),
                subject: s.subject(c),
            });
        }
    }
}

/// Between a pad with a hole and an area of its net there is a gap that only spokes cross.
/// It is measured along its middle.
fn gap(s: &Scene, p: &Placement, i: usize, net: NetId, out: &mut Faults) {
    if classes::is_solid(&s.d.board, &s.d.nets[net].class) {
        return;
    }
    let r = &s.d.board.rules;
    let spoke = r.power_track_mm.max(r.track_mm);
    let around = outline(&place::pad(p, &s.d.footprint(p.part).pads[i]).grown(r.clearance_mm / 2.0));
    let long: f64 = around.iter().map(|(a, b)| dist(*a, *b)).sum();
    let must = long - SPOKES * AT_A_CORNER * spoke;
    for layer in s.d.board.coppers() {
        let own = s.copper[layer.index()].iter().filter(|c| c.net == Some(net));
        let areas: Vec<&Indexed> = own.filter_map(|c| if let Form::Area(a) = &c.form { Some(a) } else { None }).collect();
        let open = (long - around.iter().map(|side| covered(*side, &areas)).sum::<f64>()).max(0.0);
        if open > must - EPS_MM {
            continue;
        }
        let (pad, name) = (&s.d.footprint(p.part).pads[i], &s.d.nets[net].name);
        out.add(Fault {
            code: "F017",
            rule: "spokes",
            owners: vec![Owner::Part(p.part), Owner::Area(net)],
            text: format!("the gap between {} and the area of {name} is open along only {} mm", pad_name(s.d, p.part, i), short(open)),
            at: p.apply((pad.x, pad.y)),
            layer: Some(s.d.board.copper_name(layer)),
            mm: Some((open, must)),
            help: format!(
                "keep the area {} mm away from the pad and join them by up to four spokes of {} mm: solid copper takes the heat away from the iron",
                short(r.clearance_mm),
                short(spoke)
            ),
            subject: vec![pad_path(s.d, p.part, i), name.clone()],
        });
    }
}

/// How much of a line lies in one of the areas.
fn covered((a, b): (Point, Point), areas: &[&Indexed]) -> f64 {
    let long = dist(a, b);
    let around = Rect::around([a, b]).expect("two points");
    let rims = areas.iter().flat_map(|x| x.near(&around)).map(|(c, d)| closest(a, b, c, d));
    let mut ends: Vec<f64> = rims.filter(|(p, q)| p == q).map(|(p, _)| dist(a, p)).chain([0.0, long]).collect();
    ends.sort_by(f64::total_cmp);
    let inside = |from: f64, to: f64| {
        let t = (from + to) / (2.0 * long);
        areas.iter().any(|x| x.contains((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))))
    };
    ends.windows(2).filter(|w| w[0] < w[1] && inside(w[0], w[1])).map(|w| w[1] - w[0]).sum()
}

fn dist(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot_(a.1 - b.1)
}

fn touches(c: &Copper, place: &Shape) -> bool {
    c.gap_to(place, EPS_MM).is_some_and(|g| g.mm == 0.0)
}

/// Where copper that touches a forbidden place is most in it. None if everything there
/// is allowed.
fn overlap(c: &Copper, place: &Shape, allowed: &[Polygon]) -> Option<Point> {
    let inside = [Polygon::from(place.polygon(EPS_MM / 10.0))];
    let copper = match &c.form {
        Form::Solid(s) => intersect(&[s.polygon(EPS_MM / 10.0).into()], &inside),
        Form::Area(a) => intersect(std::slice::from_ref(a.polygon), &inside),
    };
    let left = if allowed.is_empty() { copper } else { subtract(&copper, allowed) };
    let size = |p: &Polygon| area(std::slice::from_ref(p));
    let worst = left.into_iter().max_by(|a, b| size(a).total_cmp(&size(b)));
    let middle =
        worst.as_ref().and_then(|p| bounds(std::slice::from_ref(p))).map(|b| ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0));
    if allowed.is_empty() {
        return middle.or_else(|| c.gap_to(place, EPS_MM).map(|g| g.at));
    }
    middle.filter(|_| worst.is_some_and(|p| size(&p) > CRUMB_MM2))
}
