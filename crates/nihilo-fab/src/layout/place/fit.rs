//! What cannot fit: seen before the search, or explained after it has failed.

use super::model::Model;
use super::random::Random;
use super::search::{Plan, Search};
use super::{PLAN, placements};
use nihilo_geom::place::{self, Clash};
use nihilo_ir::*;
use serde_json::json;
use std::collections::BTreeSet;

/// So many conflicts are named one by one.
const SEVERAL: usize = 3;

/// Refuses what is impossible whatever the search does.
pub fn certain(m: &Model) -> Result<(), Diags> {
    for check in [fixed, surface, alone] {
        let found = check(m);
        if found.has_errors() {
            return Err(found);
        }
    }
    Ok(())
}

/// Why the best that a search has found is not good enough; `None` if it only
/// misses wishes that could be kept on a larger board.
pub fn excuse(m: &Model, found: &[Placement]) -> Option<Diags> {
    let clashes = place::clashes(m.d, found);
    if clashes.is_empty() {
        return contradiction(m.d, found);
    }
    Some(shaded_wish(m.d, found, &clashes).unwrap_or_else(|| crowded(m, found, &clashes)))
}

/// The parts whose places the source gives, among themselves.
fn fixed(m: &Model) -> Diags {
    let d = m.d;
    let placements: Vec<Placement> = d.real_parts().filter_map(|(p, _)| place::fixed(d, p)).collect();
    let mut out = Diags::default();
    for (a, b, clash) in place::clashes(d, &placements) {
        if let (None, Clash::Outline, Some((text, help))) = (b, clash, wide_edge(d, a)) {
            out.push(about(d, a, None, text).data(json!({ "edge_mm": d.board.rules.edge_mm })).help(help));
            continue;
        }
        let at = |p: PartId| placements.iter().find(|x| x.part == p).map(|x| [x.x_mm, x.y_mm]);
        let data = json!({ "clash": name_of(clash), "at": at(a) });
        let (text, help) = match b {
            Some(_) => ("the source fixes both", "give one of them another place, or none: then the compiler looks for one"),
            None => ("the source fixes it there", "give it another place, or none: then the compiler looks for one"),
        };
        out.push(about(d, a, b, format!("{}, and {text}", says(d, a, b, clash))).data(data).help(help));
    }
    let l = Layout { placements, ..Layout::default() };
    for (part, hint, by) in place::misses(d, &l) {
        let text = format!(
            "the source fixes {} where it misses its own wish `{}`{} by {}",
            d.parts[part].path,
            wish(d, part, hint),
            asked(d, part, hint),
            mm(by)
        );
        out.push(about(d, part, None, text).data(json!({ "misses_by_mm": by })).help("change the place, or the wish"));
    }
    out
}

/// Parts that need more surface than the board has.
fn surface(m: &Model) -> Diags {
    let mut out = Diags::default();
    let there = m.board.surface();
    for layer in Face::ALL {
        let needed: f64 = m.items.iter().filter(|i| !i.reaches_out).map(|i| i.surface(layer)).sum();
        if needed > there {
            let side = if layer == Face::Top { "component" } else { "solder" };
            let (w, h) = (m.board.width, m.board.height);
            let text = format!(
                "the parts do not fit: on the {side} side they need {needed:.0} mm² and the board of {} x {} has {there:.0} mm²",
                mm(w),
                mm(h)
            );
            let data = json!({ "side": side, "needed_mm2": needed, "there_mm2": there });
            out.push(Diag::error("F001", text).data(data).help(LARGER));
        }
    }
    out
}

const LARGER: &str = "make the board larger, or let parts stand on the solder side with `place .. bottom`";

/// Parts that find no place even with nothing on the board but what is fixed.
fn alone(m: &Model) -> Diags {
    let mut out = Diags::default();
    let mut s = Search::new(m, Random::new(0));
    for i in 0..m.items.len() {
        let Some(part) = m.items[i].part.filter(|_| !m.items[i].is_fixed() && !s.finds_room(i)) else { continue };
        let (w, h) = extent(m.d, part);
        if let Some((text, help)) = wide_edge(m.d, part) {
            out.push(about(m.d, part, None, text).data(json!({ "edge_mm": m.d.board.rules.edge_mm })).help(help));
            continue;
        }
        let edge = m.d.parts[part].hints.iter().position(|h| matches!(h, PlacementHint::Edge { .. }));
        let (place, help) = match edge {
            Some(h) => {
                (format!("where `{}` wants it", wish(m.d, part, h)), "make the board larger, move what is fixed, or choose another edge")
            }
            None => ("on the board".to_string(), "make the board larger, or move what is fixed"),
        };
        let cut = if m.d.board.cutouts.is_empty() { "" } else { " what is cut out of it," };
        let text = format!(
            "{} does not fit {place}: it takes {} x {}, and the board of {} x {} has no such place clear of its edge,{cut} its screws and what the source fixes",
            m.d.parts[part].path,
            mm(w),
            mm(h),
            mm(m.board.width),
            mm(m.board.height)
        );
        let data = json!({ "part_mm": [w, h], "board_mm": [m.board.width, m.board.height] });
        out.push(about(m.d, part, None, text).data(data).help(help));
    }
    out
}

/// A socket whose pads cannot keep `edge` from the edge it reaches over, wherever it
/// stands: what to say and what to do.
fn wide_edge(d: &Design, part: PartId) -> Option<(String, String)> {
    let (inside, name) = (place::short_of_edge(d, part)?, &d.parts[part].path);
    let text = format!(
        "{name} cannot reach through the edge of the board: its pads end {} inside then, and `edge` in `rules` wants {}",
        mm(inside),
        mm(d.board.rules.edge_mm)
    );
    Some((text, format!("write `edge {}mm` or less in `rules`, or take a socket whose pads lie deeper", short(inside))))
}

/// Width and height of a part with its body.
fn extent(d: &Design, part: PartId) -> (f64, f64) {
    let needs = place::needs(d, part);
    let all = needs.own.iter().map(|c| c.area).chain(needs.body.map(|b| b.0));
    let around = |a: RectMm, b: RectMm| RectMm { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) };
    all.reduce(around).map_or((0.0, 0.0), |r| (r.width(), r.height()))
}

/// Parts in each other's way in the best arrangement there is.
fn crowded(m: &Model, found: &[Placement], clashes: &[(PartId, Option<PartId>, Clash)]) -> Diags {
    let d = m.d;
    if let Some(torn) = torn(d, clashes) {
        return torn.into();
    }
    let named: Vec<String> = clashes.iter().take(SEVERAL).map(|(a, b, c)| says(d, *a, *b, *c)).collect();
    let more = clashes.len() - named.len();
    let more = if more > 0 { format!(", and {more} more") } else { String::new() };
    let needed = |layer: Face| m.items.iter().filter(|i| !i.reaches_out).map(|i| i.surface(layer)).sum::<f64>();
    let there = m.board.surface();
    let share = |layer: Face| needed(layer) / there;
    let sides = [(Face::Top, "component"), (Face::Bottom, "solder")].into_iter().filter(|(layer, _)| needed(*layer) > 0.0);
    let full: Vec<String> = sides.map(|(layer, side)| format!("{:.0} of {there:.0} mm² of the {side} side", needed(layer))).collect();
    let text = format!(
        "the parts do not fit on a board of {} x {} (they take {}); in the best arrangement found {}{more}",
        mm(m.board.width),
        mm(m.board.height),
        full.join(" and "),
        named.join(", ")
    );
    let stands =
        |p: &Placement| json!({ "part": d.parts[p.part].path, "x_mm": p.x_mm, "y_mm": p.y_mm, "rot_deg": p.rot_deg, "face": p.face });
    let all = |c: &(PartId, Option<PartId>, Clash)| json!({ "part": d.parts[c.0].path, "other": c.1.map(|b| &d.parts[b].path), "clash": name_of(c.2) });
    let data = json!({
        "clashes": clashes.iter().map(all).collect::<Vec<_>>(),
        "surface_needed": { "component_side": share(Face::Top), "solder_side": share(Face::Bottom) },
        "parts": found.len(),
        "arrangement": found.iter().map(stands).collect::<Vec<_>>(),
    });
    let mut diag = Diag::error("F001", text).data(data).help(LARGER);
    let parts: BTreeSet<PartId> = clashes.iter().take(SEVERAL).flat_map(|c| [Some(c.0), c.1]).flatten().collect();
    for p in parts {
        diag = diag.about(d.parts[p].path.clone());
    }
    diag.into()
}

/// A wish that ties a part to another one so closely that it stands below the opening in
/// the lid, which no larger board can change.
fn shaded_wish(d: &Design, found: &[Placement], clashes: &[(PartId, Option<PartId>, Clash)]) -> Option<Diags> {
    let covered = clashes.iter().filter(|c| c.2 == Clash::Covered).filter_map(|c| Some((c.0, c.1?)));
    let mut out = Diags::default();
    for (part, other) in covered.flat_map(|(a, b)| [(a, b), (b, a)]) {
        let Some(hint) = d.parts[part].hints.iter().position(|h| matches!(h, PlacementHint::Near { part, .. } if *part == other)) else {
            continue;
        };
        let parts = tied(d, [part, other].into());
        let Some(shaded) = (!keeps_all(d, &parts, 0)).then(|| shaded(d, &parts)).flatten() else { continue };
        let (whose, there) = (whose(d, part), at(d, found, &[part, other]));
        let text = format!("no place keeps the wish{whose} `{}`: there it covers the opening in the lid", wish(d, part, hint));
        out.push(about(d, part, Some(other), text).data(json!({ "at_mm": there })).help(smaller_opening(d, shaded)));
    }
    out.has_errors().then_some(out)
}

/// The author of the source has not written every wish.
fn whose(d: &Design, part: PartId) -> String {
    d.parts[part].inferred.as_ref().map(|code| format!(" of the compiler ({code})")).unwrap_or_default()
}

/// Whether the part beside which it has to stand wants it that near: the source may allow more, and then has another number.
fn asked(d: &Design, part: PartId, hint: usize) -> String {
    let PlacementHint::Near { part: to, pin: Some(at), within_mm: near } = d.parts[part].hints[hint] else { return String::new() };
    let def = d.def(to);
    let asks = |n: &Need| matches!(n, Need::Decoupling { pin, within_mm, .. } if *pin == at && *within_mm == near);
    if def.needs.iter().any(asks) { format!(", which {} asks for,", def.name) } else { String::new() }
}

/// Where parts stand, by their names.
fn at(d: &Design, placed: &[Placement], parts: &[PartId]) -> serde_json::Map<String, serde_json::Value> {
    let place = |p: &PartId| placed.iter().find(|x| x.part == *p).map(|x| (d.parts[*p].path.clone(), json!([x.x_mm, x.y_mm])));
    parts.iter().filter_map(place).collect()
}

fn smaller_opening(d: &Design, (above, from): (PartId, f64)) -> String {
    format!(
        "the opening in the lid above {} is in the way, since nothing higher than {} may stand below it: make it smaller, or relax the wish",
        d.parts[above].path,
        mm(from)
    )
}

/// Whether wishes stay unkept with nothing on the board but the parts they are
/// about.
fn contradiction(d: &Design, found: &[Placement]) -> Option<Diags> {
    let l = Layout { placements: found.to_vec(), ..Layout::default() };
    let missed = place::misses(d, &l);
    let parts = tied(d, concerned(d, missed.iter().map(|m| (m.0, m.1))));
    let m = Model::of(d, &parts);
    let (mut least, mut best) = (missed, l);
    for seed in 0..3 {
        let l = Layout { placements: thorough(&m, seed), ..Layout::default() };
        let still = place::misses(d, &l);
        if still.is_empty() && place::clashes(d, &l.placements).is_empty() {
            return None;
        }
        if !still.is_empty() && still.len() < least.len() {
            (least, best) = (still, l);
        }
    }
    let from = concerned(d, least.iter().map(|m| (m.0, m.1)));
    let guilty = guilty(d, &parts, &from, &least);
    if !guilty.is_empty() && !hopeless(d, &guilty) {
        return None;
    }
    let mut out = Diags::default();
    if guilty.len() > 1 {
        out.push(blame(d, &guilty).data(json!({ "misses_by_mm": least.iter().map(|x| x.2).sum::<f64>() })));
        return Some(out);
    }
    let shaded = shaded(d, &parts);
    for (part, hint, by) in least {
        let concerned: Vec<PartId> = [Some(part), partner(&d.parts[part].hints[hint])].into_iter().flatten().collect();
        let placed = concerned.iter().filter_map(|p| Some((p, best.placement(*p)?)));
        let places: Vec<String> =
            placed.map(|(p, at)| format!("{} at {}mm {}mm", d.parts[*p].path, short(at.x_mm), short(at.y_mm))).collect();
        let text = format!(
            "no place keeps the wish{} `{}`{}: the best has {} and misses it by {}",
            whose(d, part),
            wish(d, part, hint),
            asked(d, part, hint).trim_end_matches(','),
            places.join(", "),
            mm(by)
        );
        let relax = || "relax it, or what else ties these parts, or make the board larger".into();
        let help = shaded.map_or_else(relax, |s| smaller_opening(d, s));
        let data = json!({ "misses_by_mm": by, "at_mm": at(d, &best.placements, &concerned) });
        out.push(about(d, part, None, text).data(data).help(help));
    }
    Some(out)
}

/// The part without whose opening in the lid all wishes could be kept, and how high
/// others may be below it.
fn shaded(d: &Design, parts: &[PartId]) -> Option<(PartId, f64)> {
    parts.iter().find_map(|&p| {
        let from = place::needs(d, p).open.iter().map(|o| o.1).reduce(f64::min)?;
        let mut without = d.clone();
        let def = &mut without.defs[d.parts[p].def];
        for body in def.footprints[d.parts[p].footprint].body.iter_mut().chain([&mut def.body]) {
            body.openings.retain(|o| o.kind == OpeningKind::Plug);
        }
        keeps_all(&without, parts, 0).then_some((p, from))
    })
}

/// The wishes about the parts of the missed ones without any of which all others
/// of them could be kept: as many as contradict each other, and not one more. None if it
/// would take too long to find out. The parts in `always` stay on the board.
fn guilty(d: &Design, parts: &[PartId], always: &BTreeSet<PartId>, missed: &[(PartId, usize, f64)]) -> Vec<(PartId, usize)> {
    /// Searches times parts.
    const MOST: usize = 400;
    let was_missed = |w: &(PartId, usize)| missed.iter().any(|m| (m.0, m.1) == *w);
    let mut needed: Vec<(PartId, usize)> = parts.iter().flat_map(|p| (0..d.parts[*p].hints.len()).map(move |h| (*p, h))).collect();
    if needed.len() * parts.len() > MOST {
        return Vec::new();
    }
    // The last to be left out are the first to stay.
    needed.sort_by_key(|w| (was_missed(w), *w));
    for w in needed.clone() {
        let others: Vec<(PartId, usize)> = needed.iter().copied().filter(|x| *x != w).collect();
        let less = with_only(d, parts, &others);
        if !keeps_all(&less, &tied(&less, always.clone()), 0) {
            needed = others;
        }
    }
    needed.sort_by_key(|w| (!was_missed(w), *w));
    needed
}

/// Wishes that leave these parts no room even with nothing else on the board.
pub fn torn(d: &Design, clashes: &[(PartId, Option<PartId>, Clash)]) -> Option<Diag> {
    let parts = tied(d, clashes.iter().flat_map(|c| [Some(c.0), c.1]).flatten().collect());
    let without = with_only(d, &parts, &[]);
    if !keeps_all(&without, &parts, 0) || (0..3).any(|seed| keeps_all(d, &parts, seed)) {
        return None;
    }
    let guilty = guilty(d, &parts, &parts.iter().copied().collect(), &[]);
    (!guilty.is_empty() && hopeless(d, &guilty)).then(|| blame(d, &guilty))
}

/// Whether many searches for these parts alone keep none of them all. One that fails may
/// have missed a place that is just large enough, and such a wish must not be blamed.
fn hopeless(d: &Design, wishes: &[(PartId, usize)]) -> bool {
    let parts = Vec::from_iter(concerned(d, wishes.iter().copied()));
    let alone = with_only(d, &parts, wishes);
    !(1..=8).any(|seed| keeps_all(&alone, &parts, seed))
}

fn blame(d: &Design, guilty: &[(PartId, usize)]) -> Diag {
    let all: Vec<String> = guilty.iter().map(|(p, h)| format!("`{}`", wish(d, *p, *h))).collect();
    let (text, help) = match &all[..] {
        [one] => (format!("no place keeps the wish {one}"), "relax it"),
        _ => (format!("no place keeps these wishes together: {}", all.join(", ")), "relax one of them"),
    };
    let first = about(d, guilty[0].0, None, text).help(help);
    guilty[1..].iter().fold(first, |e, (part, _)| e.about(d.parts[*part].path.clone()))
}

/// The design without any other wish of these parts.
fn with_only(d: &Design, parts: &[PartId], wishes: &[(PartId, usize)]) -> Design {
    let mut d = d.clone();
    for &p in parts {
        let mut hint = 0..;
        d.parts[p].hints.retain(|_| wishes.contains(&(p, hint.next().unwrap())));
    }
    d
}

fn keeps_all(d: &Design, parts: &[PartId], seed: u64) -> bool {
    let l = Layout { placements: thorough(&Model::of(d, parts), seed), ..Layout::default() };
    place::misses(d, &l).is_empty() && place::clashes(d, &l.placements).is_empty()
}

fn thorough(m: &Model, seed: u64) -> Vec<Placement> {
    let mut s = Search::new(m, Random::new(seed));
    s.run(&Plan { steps: 2 * PLAN.steps, ..PLAN });
    placements(&s.now)
}

/// These parts and all that wishes tie to them. What is fixed ties nothing
/// further.
fn tied(d: &Design, from: BTreeSet<PartId>) -> Vec<PartId> {
    let pairs: Vec<(PartId, PartId)> =
        d.real_parts().flat_map(|(a, p)| p.hints.iter().filter_map(move |h| Some((a, partner(h)?)))).collect();
    let mut parts = from;
    loop {
        let loose = |p: &PartId| parts.contains(p) && place::fixed(d, *p).is_none();
        let more: Vec<PartId> = pairs.iter().filter(|(a, b)| loose(a) || loose(b)).flat_map(|(a, b)| [*a, *b]).collect();
        let before = parts.len();
        parts.extend(more);
        if parts.len() == before {
            return parts.into_iter().collect();
        }
    }
}

/// The parts of these wishes, both of each: what is fixed ties nothing further.
fn concerned(d: &Design, wishes: impl Iterator<Item = (PartId, usize)>) -> BTreeSet<PartId> {
    wishes.flat_map(|(part, hint)| [Some(part), partner(&d.parts[part].hints[hint])]).flatten().collect()
}

fn partner(h: &PlacementHint) -> Option<PartId> {
    match *h {
        PlacementHint::Near { part, .. } | PlacementHint::Away { part, .. } => Some(part),
        _ => None,
    }
}

/// A wish as it stands in a board block.
fn wish(d: &Design, part: PartId, hint: usize) -> String {
    let name = |part: PartId, pin: Option<usize>| pin.map_or(d.parts[part].path.clone(), |pin| d.pin_path(PinRef { part, pin }));
    let own = name(part, None);
    match d.parts[part].hints[hint] {
        PlacementHint::At { x_mm, y_mm, rot_deg } => {
            let turned = if rot_deg == 0.0 { String::new() } else { format!(" rot {}deg", short(rot_deg)) };
            format!("place {own} at {}mm {}mm{turned}", short(x_mm), short(y_mm))
        }
        PlacementHint::Edge { side, at_mm } => {
            let along = at_mm.map_or(String::new(), |v| format!(" at {}mm", short(v)));
            format!("place {own} edge {}{along}", format!("{side:?}").to_lowercase())
        }
        PlacementHint::Near { part, pin, within_mm } => format!("place {own} near {} within {}mm", name(part, pin), short(within_mm)),
        PlacementHint::Away { part, at_least_mm } => format!("place {own} away {} {}mm", name(part, None), short(at_least_mm)),
        PlacementHint::Feels { part } => format!("place {own} feels {}", name(part, None)),
        PlacementHint::Bottom => format!("place {own} bottom"),
    }
}

fn about(d: &Design, a: PartId, b: Option<PartId>, text: String) -> Diag {
    let diag = Diag::error("F001", text).about(d.parts[a].path.clone()).at_opt(d.parts[a].origin.as_ref());
    match b {
        Some(b) => diag.about(d.parts[b].path.clone()),
        None => diag,
    }
}

fn says(d: &Design, a: PartId, b: Option<PartId>, clash: Clash) -> String {
    let (d, path) = (d, |p: PartId| &d.parts[p].path);
    let name = |p: PartId| format!("{} ({})", path(p), d.parts[p].refdes);
    match b {
        Some(b) => format!("{} and {} {clash}", name(a), name(b)),
        None => format!("{} {clash}", name(a)),
    }
}

fn name_of(c: Clash) -> String {
    format!("{c:?}").to_lowercase()
}

fn mm(v: f64) -> String {
    format!("{} mm", short(v))
}

/// To a hundredth, without zeros at the end.
fn short(v: f64) -> String {
    let text = format!("{v:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}
