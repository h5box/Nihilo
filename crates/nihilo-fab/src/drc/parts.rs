//! Parts in each other's way, and wishes of the source that a layout does not keep.

use super::fault::{short, spot};
use nihilo_geom::place::{self, Clash};
use nihilo_geom::{Shape, surface};
use nihilo_ir::*;
use serde_json::json;

/// Places this close are the same.
const SAME_MM: f64 = 0.001;

pub fn clashes(d: &Design, l: &Layout, out: &mut Diags) {
    for (a, b, clash) in place::clashes(d, &l.placements) {
        let (one, at) = (&d.parts[a], l.placement(a).expect("clashes are between placed parts"));
        let place = spot((at.x_mm, at.y_mm), Some(at.layer));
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
            Clash::Screw => "move the part away from the screw, or the screws with `screws .. inset`",
            Clash::Outline => "move the part inwards, or make the board larger",
        };
        out.push(diag.help(help).data(json!({ "clash": format!("{clash:?}").to_lowercase(), "at": [at.x_mm, at.y_mm] })));
    }
}

pub fn wishes(d: &Design, l: &Layout, out: &mut Diags) {
    for (part, hint, by) in place::misses(d, l) {
        let (p, at) = (&d.parts[part], l.placement(part).expect("only placed parts miss a wish"));
        let place = spot((at.x_mm, at.y_mm), Some(at.layer));
        let text = match p.hints[hint] {
            PlacementHint::Bottom => format!("{} at {place} is not on the solder side, as the source asks", p.path),
            ref h => format!("{} at {place} misses its place by {} mm: {}", p.path, short(by), wish(d, h)),
        };
        let diag = Diag::error("F021", text).about(p.path.clone()).at_opt(p.origin.as_ref());
        out.push(diag.help("move the part, or relax the wish in the source").data(json!({ "misses_by_mm": by, "at": [at.x_mm, at.y_mm] })));
    }
    for p in l.placements.iter().filter(|p| p.layer == Layer::Bottom && !d.is_below(p.part)) {
        let part = &d.parts[p.part];
        let text = format!("{} at {} is on the solder side, which nobody asked for", part.path, spot((p.x_mm, p.y_mm), None));
        let help = format!("put it on the component side, or write `place {} bottom`", part.path);
        out.push(Diag::error("F021", text).about(part.path.clone()).at_opt(part.origin.as_ref()).help(help));
    }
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
        PlacementHint::Bottom => "bottom".into(),
    }
}

/// Texts of the source are printed, and where they belong.
pub fn texts(d: &Design, l: &Layout, out: &mut Diags) {
    for t in &d.board.texts {
        let same: Vec<&SilkText> = l.texts.iter().filter(|x| x.text == t.text && x.layer == Layer::Top).collect();
        let complaint = match (t.place, same.first()) {
            (_, None) => Some(("is missing on the component side".to_string(), Vec::new())),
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
            let mut diag = Diag::error("F021", format!("the text {:?} {what}", t.text)).help("print it where the source puts it");
            diag.subject = subject;
            out.push(diag);
        }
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
