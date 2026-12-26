//! Parts in each other's way, and wishes of the source that a layout does not keep.

use super::fault::{short, spot};
use nihilo_geom::place::{self, Clash, MILLED_MM};
use nihilo_geom::{Shape, surface};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use serde_json::json;

/// Places this close are the same.
const SAME_MM: f64 = 0.001;
/// Between two texts.
const GAP_MM: f64 = 0.2;
/// Cosine of one degree.
const STRAIGHT: f64 = 0.99985;

pub fn clashes(d: &Design, l: &Layout, out: &mut Diags) {
    for (a, b, clash) in place::clashes(d, &l.placements) {
        let (one, at) = (&d.parts[a], l.placement(a).expect("clashes are between placed parts"));
        let place = spot((at.x_mm, at.y_mm), Some(at.face.into()));
        let text = match b {
            Some(b) => format!("{} at {place} and {} {clash}", one.path, d.parts[b].path),
            None => format!("{} at {place} {clash}", one.path),
        };
        let mut diag = Diag::error("F020", text).about(one.path.clone()).at_opt(one.origin.as_ref());
        if let Some(b) = b {
            diag = diag.about(d.parts[b].path.clone());
        }
        let help = match clash {
            Clash::Floor | Clash::Body | Clash::Covered => "move one of the two",
            Clash::Plugs | Clash::Barred => "move one of the two along the edge, or to another one",
            Clash::Cutout => "move the part away from the cut-out, or the cut-out with `cutout .. at`",
            Clash::Screw => "move the part away from the screw, or the screws with `screws .. inset`",
            Clash::Loose => "move the part, or let the `body` in `board` lie higher or elsewhere",
            Clash::Outline => "move the part inwards, or make the board larger",
        };
        out.push(diag.help(help).data(json!({ "clash": format!("{clash:?}").to_lowercase(), "at": [at.x_mm, at.y_mm] })));
    }
}

pub fn wishes(d: &Design, l: &Layout, out: &mut Diags) {
    let misses = place::misses(d, l);
    for &(part, hint, by) in &misses {
        let (p, at) = (&d.parts[part], l.placement(part).expect("only placed parts miss a wish"));
        let place = spot((at.x_mm, at.y_mm), Some(at.face.into()));
        let text = match p.hints[hint] {
            PlacementHint::Bottom => format!("{} at {place} is not on the solder side, as the source asks", p.path),
            ref h => format!("{} at {place} misses its place by {} mm: {}", p.path, short(by), wish(d, h)),
        };
        let diag = Diag::error("F021", text).about(p.path.clone()).at_opt(p.origin.as_ref());
        out.push(diag.help("move the part, or relax the wish in the source").data(json!({ "misses_by_mm": by, "at": [at.x_mm, at.y_mm] })));
    }
    // Where a part misses its place, that is the fault.
    let place = |h: &PlacementHint| matches!(h, PlacementHint::At { .. } | PlacementHint::Edge { .. });
    let misplaced = |part: PartId| misses.iter().any(|m| m.0 == part && place(&d.parts[part].hints[m.1]));
    for diag in l.placements.iter().filter(|p| !misplaced(p.part)).filter_map(|p| shut(d, p)) {
        out.push(diag);
    }
    for p in l.placements.iter().filter(|p| p.face == Face::Bottom && !d.is_below(p.part)) {
        let part = &d.parts[p.part];
        let text = format!("{} at {} is on the solder side, which nobody asked for", part.path, spot((p.x_mm, p.y_mm), None));
        let help = format!("put it on the component side, or write `place {} bottom`", part.path);
        out.push(Diag::error("F021", text).about(part.path.clone()).at_opt(part.origin.as_ref()).help(help));
    }
}

/// A socket that does not reach through the edge, whoever put it there: no plug goes in.
fn shut(d: &Design, p: &Placement) -> Option<Diag> {
    let part = &d.parts[p.part];
    let what = match short_of_edge(d, p, d.footprint(p.part).edge?) {
        Some(inside) if inside < MILLED_MM + SAME_MM => return None,
        Some(inside) => format!("ends {} mm inside", short(inside)),
        None => "faces none".into(),
    };
    let text =
        format!("{} at {} has to reach through an edge of the board but {what}", part.path, spot((p.x_mm, p.y_mm), Some(p.face.into())));
    let help = format!("write `place {} edge` and the side, or leave the place to the compiler", part.path);
    Some(Diag::error("F021", text).about(part.path.clone()).at_opt(part.origin.as_ref()).help(help))
}

/// How far inside the edge a part ends that should reach through it; negative if it ends
/// beyond. None if it faces no edge.
fn short_of_edge(d: &Design, p: &Placement, e: EdgeMount) -> Option<f64> {
    let b = &d.board;
    let out = match e.faces {
        Side::Left => (-1.0, 0.0),
        Side::Right => (1.0, 0.0),
        Side::Top => (0.0, 1.0),
        Side::Bottom => (0.0, -1.0),
    };
    let at = |mm: f64| p.apply((mm * out.0, mm * out.1));
    let (end, next) = (at(e.offset_mm), at(e.offset_mm + 1.0));
    let sides = [
        ((-1.0, 0.0), Side::Left, end.0, p.y_mm),
        ((1.0, 0.0), Side::Right, b.width_mm - end.0, p.y_mm),
        ((0.0, -1.0), Side::Bottom, end.1, p.x_mm),
        ((0.0, 1.0), Side::Top, b.height_mm - end.1, p.x_mm),
    ];
    let faced = sides.into_iter().find(|((x, y), ..)| (next.0 - end.0) * x + (next.1 - end.1) * y > STRAIGHT);
    // The end of a socket is straight. A round edge counts where the two meet.
    faced.map(|(_, side, inside, along)| inside - place::Dock::new(d, p.part, side).bow(along))
}

/// The wish in the words of the source.
fn wish(d: &Design, h: &PlacementHint) -> String {
    let name = |part: PartId, pin: Option<usize>| match pin {
        Some(pin) => d.pin_path(PinRef { part, pin }),
        None => d.parts[part].path.clone(),
    };
    match *h {
        PlacementHint::At { x_mm, y_mm, rot_deg } => format!("at {}mm {}mm rot {}deg", short(x_mm), short(y_mm), short(rot_deg)),
        PlacementHint::Edge { side, at_mm } => {
            let along = at_mm.map_or(String::new(), |v| format!(" at {}mm", short(v)));
            format!("edge {}{along}", format!("{side:?}").to_lowercase())
        }
        PlacementHint::Near { part, pin, within_mm } => format!("near {} within {}mm", name(part, pin), short(within_mm)),
        PlacementHint::Away { part, at_least_mm } => format!("away {} {}mm", name(part, None), short(at_least_mm)),
        PlacementHint::Feels { part } => format!("feels {}", name(part, None)),
        PlacementHint::Bottom => "bottom".into(),
    }
}

/// Large ceramic capacitors where the board bends, all in one warning.
pub fn brittle(d: &Design, l: &Layout, out: &mut Diags) {
    let mut found: Vec<(PartId, f64)> =
        l.placements.iter().filter(|p| place::is_brittle(d, p.part)).map(|p| (p.part, place::from_bend(d, p))).collect();
    found.retain(|(_, mm)| *mm < place::BEND_MM - SAME_MM);
    found.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let Some(&(first, mm)) = found.first() else { return };
    let part = &d.parts[first];
    let more = match found.len() - 1 {
        0 => String::new(),
        1 => format!(", another one less than {} mm", short(place::BEND_MM)),
        n => format!(", {n} others less than {} mm", short(place::BEND_MM)),
    };
    let text = format!(
        "{} is {} mm from the edge of the board or a screw{more}: ceramic of this size cracks when the board bends",
        part.path,
        short(mm.max(0.0))
    );
    let help = format!("keep {} mm, take several smaller capacitors, or one with flexible ends", short(place::BEND_MM));
    let mut diag = Diag::warning("F028", text).at_opt(part.origin.as_ref());
    for (p, _) in &found {
        diag = diag.about(d.parts[*p].path.clone());
    }
    out.push(diag.help(help).data(json!({ "is_mm": mm, "wanted_mm": place::BEND_MM })));
}

/// Texts of the source are printed, and where they belong. So are the designators that
/// somebody looks for with a soldering iron in the hand.
pub fn texts(d: &Design, l: &Layout, out: &mut Diags) {
    for t in &d.board.texts {
        let layer = surface::text_face(d, l, t);
        let same: Vec<&SilkText> = l.texts.iter().filter(|x| x.text == t.text && x.face == layer).collect();
        let mut help = "print it where the source puts it".to_string();
        let complaint = match (t.place, same.first()) {
            (TextPlace::Near { part, pin }, None) => {
                help = no_room(d, part, pin);
                let name = pin.map_or_else(|| d.parts[part].path.clone(), |pin| d.pin_path(PinRef { part, pin }));
                Some((format!("is not printed beside {name} on {}", side(layer)), vec![name]))
            }
            (TextPlace::At { .. }, None) => Some((format!("is missing on {}", side(layer)), Vec::new())),
            (TextPlace::At { x_mm, y_mm, rot_deg }, Some(first)) => {
                let kept = |x: &&SilkText| {
                    let turn = (x.rot_deg - rot_deg + 180.0).rem_euclid(360.0) - 180.0;
                    (x.x_mm - x_mm).abs() < SAME_MM && (x.y_mm - y_mm).abs() < SAME_MM && turn.abs() < SAME_MM
                };
                let is = spot((first.x_mm, first.y_mm), None);
                (!same.iter().any(kept)).then(|| (format!("is at {is}, not at {}", spot((x_mm, y_mm), None)), Vec::new()))
            }
            (TextPlace::Near { part, pin: Some(pin) }, Some(_)) => {
                let wrong: Vec<Option<PinRef>> = same.iter().filter_map(|x| misleads(d, l, x, PinRef { part, pin })).collect();
                // One text that is right is enough: the same word may stand at two pins.
                (wrong.len() == same.len()).then(|| {
                    let other = wrong[0].map_or("another pad".into(), |r| d.pin_path(r));
                    let own = d.pin_path(PinRef { part, pin });
                    (format!("is closer to {other} than to {own}, which it names"), vec![own])
                })
            }
            (TextPlace::Near { .. }, Some(_)) => None,
        };
        if let Some((what, subject)) = complaint {
            let mut diag = Diag::error("F021", format!("the text {:?} {what}", t.text)).help(help);
            diag.subject = subject;
            out.push(diag);
        }
    }
    for p in &l.placements {
        let part = &d.parts[p.part];
        if part.source.by_hand && !l.texts.iter().any(|t| t.text == part.refdes && t.face == p.face) {
            let text = format!("{} is soldered by hand, and its designator {} is not printed on {}", part.path, part.refdes, side(p.face));
            let help = "somebody fits it by hand and cannot find its place on the board: leave room for the letters beside it, or make the board larger";
            out.push(Diag::note("F021", text).about(part.path.clone()).at_opt(part.origin.as_ref()).help(help));
        }
    }
}

fn side(layer: Face) -> &'static str {
    match layer {
        Face::Top => "the component side",
        Face::Bottom => "the solder side",
    }
}

/// What helps where a text finds no place beside a part or its pin.
fn no_room(d: &Design, part: PartId, pin: Option<usize>) -> String {
    let (name, high) = (&d.parts[part].path, d.board.rules.silk_text_mm);
    let Some(pin) = pin else {
        return format!("leave room beside {name}, or say where the text goes: `text .. at`");
    };
    let copper = d.footprint(part).pads.iter().filter(|x| x.kind != PadKind::Npth);
    let (own, others): (Vec<&Pad>, Vec<&Pad>) = copper.partition(|x| d.pad_pin(part, x) == Some(PinRef { part, pin }));
    let gaps = own.iter().flat_map(|a| others.iter().map(move |b| (a.x - b.x).hypot_(a.y - b.y)));
    let pitch = gaps.fold(f64::INFINITY, f64::min);
    let instead = format!("name the part instead with `text .. near {name}`, or say where the text goes with `text .. at`");
    if pitch < high + GAP_MM {
        format!(
            "the next pin is {} mm away and letters are {} mm high, so hardly any place is closer to this pin than to that one: {instead}",
            short(pitch),
            short(high)
        )
    } else {
        format!("other parts, holes or texts take the room where it would be closest to this pin: move them away, {instead}")
    }
}

/// If the pad closest to a text is not one of the pin it names: the pin of that pad.
fn misleads(d: &Design, l: &Layout, t: &SilkText, pin: PinRef) -> Option<Option<PinRef>> {
    let p = l.placement(pin.part)?;
    let strokes = surface::letters(t, &d.board.rules);
    let far = |pad: &Pad| {
        let shape = place::pad(p, pad);
        strokes.iter().map(|(a, b)| shape.distance(&Shape::stroke(*a, *b, 0.0))).fold(f64::INFINITY, f64::min)
    };
    let nearest = d.footprint(pin.part).pads.iter().filter(|x| x.kind != PadKind::Npth).min_by(|a, b| far(a).total_cmp(&far(b)))?;
    let found = d.pad_pin(pin.part, nearest);
    (found != Some(pin)).then_some(found)
}
