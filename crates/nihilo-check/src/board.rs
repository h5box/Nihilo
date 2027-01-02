//! Space: does everything fit on the board, and the board into its enclosure?

use crate::facts::Facts;
use nihilo_geom::edge::{self, Fault};
use nihilo_geom::{Shape, font, place, surface};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_mech::{AIR_MM, Reason, troubles};
use std::collections::BTreeMap;

/// Less than this is rounding.
const EPS_MM: f64 = 0.0005;

pub fn check(f: &Facts, out: &mut Diags) {
    loose(f, out);
    rules(f.d, out);
    outline(f.d, out);
    cutouts(f.d, out);
    footprints(f, out);
    texts(f.d, out);
    fill(f, out);
    fixed(f, out);
    size(f, out);
    enclosure(f, out);
    hanging(f, out);
    heights(f, out);
    for (id, p) in f.d.real_parts() {
        let placed = p.hints.iter().any(|h| matches!(h, PlacementHint::Edge { .. } | PlacementHint::At { .. }));
        if f.d.footprint(id).edge.is_some() && !placed {
            out.push(
                f.about(Diag::warning("C033", format!("{} has to reach through a board edge, but none is chosen", p.path)), id)
                    .help(format!("add `place {} edge bottom` to `board`", p.path)),
            );
        }
    }
}

/// Cables pull at a board. One plug may hold it, as in a stick; with two it has to be held itself.
fn loose(f: &Facts, out: &mut Diags) {
    let d = f.d;
    let at_edge = |id: &PartId| d.def(*id).class == PartClass::Connector && d.footprint(*id).edge.is_some();
    let plugs: Vec<PartId> = d.real_parts().map(|(id, _)| id).filter(at_edge).collect();
    if plugs.len() < 2 || !d.board.holes.is_empty() || d.enclosure.is_some() {
        return;
    }
    let text = format!("nothing holds the board: {} plugs for cables, no hole and no enclosure", plugs.len());
    out.push(Diag::note("C064", text).help("for example `screws \"M3\" inset 4mm` in `board`"));
}

/// An outline that cannot be drawn or milled, and holes and letters outside of it.
fn outline(d: &Design, out: &mut Diags) {
    let b = &d.board;
    if b.outline.is_empty() {
        return;
    }
    let short = |mm: f64| (mm * 100.0).round() / 100.0;
    let at = |i: usize| format!("{}, {} mm", b.outline[i].x_mm, b.outline[i].y_mm);
    let side = |i: usize| {
        let (a, b) = (&b.outline[i], &b.outline[(i + 1) % b.outline.len()]);
        format!("({}, {}) and ({}, {})", a.x_mm, a.y_mm, b.x_mm, b.y_mm)
    };
    let mut wrong = |text: String, help: String| out.push(Diag::error("C030", text).at_opt(d.said(&["outline", "board"])).help(help));
    match edge::fault(&b.outline) {
        None => {}
        Some(Fault::FewCorners) => return wrong("the outline has less than three corners".into(), "write more of them".into()),
        Some(Fault::NoCorner(i)) => {
            return wrong(
                format!("the outline has no corner at {}: it goes straight on, or back", at(i)),
                "leave it out, or move it".into(),
            );
        }
        Some(Fault::Radius(i, most)) => {
            let text = format!("a corner of {} mm at {} does not fit between its neighbours", b.outline[i].r_mm, at(i));
            return wrong(text, format!("write `corner {}mm` or less there", (most * 100.0).floor() / 100.0));
        }
        Some(Fault::Crossing(i, k)) => {
            return wrong(
                format!("the outline crosses itself: the side between {} and the one between {}", side(i), side(k)),
                "write the corners in the order in which one passes them on the way around the board".into(),
            );
        }
    }
    let ring = nihilo_geom::exact::bounds(&edge::ring(b));
    let (w, h) = (b.width_mm, b.height_mm);
    let off = [ring.min.0, ring.min.1, w - ring.max.0, h - ring.max.1].into_iter().fold(0.0, f64::max);
    if off > EPS_MM {
        let text = format!("the outline ends {} mm inside of its outermost corner, which is rounded off", short(off));
        wrong(text, "move that corner as far outwards, or write it without `corner`: the size of the board counts to it".into());
    }
    let cutter = Cutout::CUTTER_MM / 2.0;
    for i in edge::unmilled(b) {
        let text = format!("no cutter gets into the outline at its corner {}", at(i));
        let help = format!(
            "the factory mills with {} mm: give corners that point inwards `corner {cutter}mm` or more, and notches that width",
            2.0 * cutter
        );
        wrong(text, help);
    }
    let pieces = edge::missing(b);
    let gap = |s: &Shape| pieces.iter().map(|p| p.distance(s)).fold(f64::INFINITY, f64::min);
    let wall = b.rules.edge_mm.max(BoardSpec::HOLE_TO_EDGE_MM);
    let holes = b.holes.iter().map(|h| (format!("the hole at {}, {} mm", h.x_mm, h.y_mm), Shape::disc((h.x_mm, h.y_mm), h.drill_mm)));
    let cut = b.cutouts.iter().map(|c| (format!("the cut-out at {}, {} mm", c.x_mm, c.y_mm), place::cutout(c)));
    for (name, shape) in holes.chain(cut) {
        if gap(&shape) < wall - EPS_MM {
            wrong(
                format!("{name} is not on the board, or too close to its edge"),
                format!("{wall} mm of the board have to stay beside it"),
            );
        }
    }
    for t in &b.texts {
        let TextPlace::At { x_mm, y_mm, rot_deg } = t.place else { continue };
        let printed = SilkText { text: t.text.clone(), face: Face::Top, x_mm, y_mm, rot_deg };
        let strokes = surface::letters(&printed, &b.rules).into_iter().map(|(p, q)| Shape::stroke(p, q, b.rules.silk_width_mm));
        if strokes.map(|s| gap(&s)).fold(f64::INFINITY, f64::min) < surface::INK_GAP_MM - EPS_MM {
            let text = format!("the text `{}` is not on the board, or too close to its edge", t.text.escape_debug());
            let help = format!("{} mm stay free of ink along the edge", surface::INK_GAP_MM);
            out.push(Diag::error("C038", text).at_opt(d.said(&["outline", "board"])).help(help));
        }
    }
}

/// Pieces that no cutter mills, or that leave the board in two or hanging by a thread.
fn cutouts(d: &Design, out: &mut Diags) {
    let b = &d.board;
    // Of board, beside a cut-out: as much as beside a hole.
    let wall = b.rules.edge_mm.max(BoardSpec::HOLE_TO_EDGE_MM);
    let short = |mm: f64| (mm * 100.0).round() / 100.0;
    let screws = b.holes.iter().map(|h| (format!("the hole at {}, {} mm", h.x_mm, h.y_mm), Shape::disc((h.x_mm, h.y_mm), h.drill_mm)));
    let screws: Vec<(String, Shape)> = screws.collect();
    let name = |c: &Cutout| format!("the cut-out at {}, {} mm", c.x_mm, c.y_mm);
    for (i, c) in b.cutouts.iter().enumerate() {
        let mut wrong = |what: String, help: String| {
            let word = format!("cutout {i}");
            out.push(Diag::error("C030", format!("{} {what}", name(c))).at_opt(d.said(&[&word, "board"])).help(help));
        };
        let (narrow, cutter) = (c.w_mm.min(c.h_mm), Cutout::CUTTER_MM);
        if narrow < cutter - EPS_MM {
            wrong(format!("is {narrow} mm wide"), format!("the factory mills it with a cutter of {cutter} mm: make it as wide"));
            continue;
        }
        if c.corner_mm < cutter / 2.0 - EPS_MM {
            let least = cutter / 2.0;
            wrong(format!("has corners of {} mm", c.corner_mm), format!("a cutter of {cutter} mm leaves `corner {least}mm` at least"));
        }
        let shape = place::cutout(c);
        let deep = shape.polygon(EPS_MM).into_iter().map(|p| b.depth_mm(p.0, p.1)).fold(f64::INFINITY, f64::min);
        if deep < wall - 2.0 * EPS_MM {
            let what =
                if deep <= 0.0 { "breaks through the edge of the board".into() } else { format!("is {} mm from the edge", short(deep)) };
            wrong(what, format!("{wall} mm of the board have to stay beside it: move it inwards or make it smaller"));
        }
        let before = b.cutouts[..i].iter().map(|o| (name(o), place::cutout(o)));
        for (other, _) in screws.iter().cloned().chain(before).filter(|(_, o)| shape.distance(o) < wall - EPS_MM) {
            wrong(format!("is too close to {other}"), format!("{wall} mm of the board have to stay between them"));
        }
    }
}

/// Nothing finer than the factory can make, which depends on copper and thickness.
fn rules(d: &Design, out: &mut Diags) {
    let b = &d.board;
    const ROUNDING_MM: f64 = 1e-9;
    let rounded_up = |mm: f64| ((mm - ROUNDING_MM) * 1000.0).ceil() / 1000.0;
    let limits = b.finest().named().into_iter().zip(DesignRules::LIMIT.named());
    for ((word, ours), ((_, limit), (_, usual))) in b.rules.named().into_iter().zip(limits) {
        if ours >= limit - ROUNDING_MM {
            continue;
        }
        let of = match word {
            _ if limit == usual => String::new(),
            "via" | "drill" => format!(" in a board of {} mm", b.thickness_mm),
            _ => format!(" in copper of {} um", (b.copper_um * 100.0).round() / 100.0),
        };
        // A rule that nobody wrote is broken by what makes the board harder to etch or drill.
        let (rule, cause) = if matches!(word, "via" | "drill") { ("via", "thickness") } else { (word, "copper") };
        let place = d.said(&[rule, cause, "board"]);
        let limit = rounded_up(limit);
        let rule = if word == "drill" {
            format!("via {}mm drill {limit}mm", rounded_up(b.rules.via_mm.max(limit + 0.1)))
        } else {
            format!("{word} {limit}mm")
        };
        out.push(
            Diag::error("C037", format!("`{word} {ours}mm` is finer than a factory can make it{of}, {limit} mm at best"))
                .at_opt(place)
                .help(format!("write `rules {{ {rule} }}` in `board`")),
        );
    }
}

/// Characters that the font of the silkscreen lacks would come back from the factory as
/// empty boxes.
fn texts(d: &Design, out: &mut Diags) {
    let b = &d.board;
    for t in &b.texts {
        if let TextPlace::At { x_mm, y_mm, rot_deg } = t.place {
            let printed = SilkText { text: t.text.clone(), face: Face::Top, x_mm, y_mm, rot_deg };
            let ends = surface::letters(&printed, &b.rules).into_iter().flat_map(|(from, to)| [from, to]);
            let left = ends.map(|p| b.depth_mm(p.0, p.1)).reduce(f64::min).map_or(f64::INFINITY, |mm| mm - b.rules.silk_width_mm / 2.0);
            if left < surface::INK_GAP_MM - EPS_MM {
                let what = match left < 0.0 {
                    true => format!("reaches {} mm beyond the edge of the board", short(-left)),
                    false => format!("is {} mm from the edge of the board and would be cut", short(left)),
                };
                let text = format!("the text `{}` {what}", t.text.escape_debug());
                let help = format!(
                    "{} mm stay free of ink along the edge: move it {} mm inwards",
                    surface::INK_GAP_MM,
                    short(surface::INK_GAP_MM - left)
                );
                out.push(Diag::error("C038", text).help(help));
            }
        }
        unwritten(&t.text, "printed", out);
    }
    for t in d.enclosure.iter().flat_map(|e| &e.texts) {
        unwritten(&t.text, "cut into the enclosure", out);
    }
}

fn unwritten(text: &str, how: &str, out: &mut Diags) {
    let mut missing: Vec<String> = Vec::new();
    for c in text.chars().filter(|c| !font::has(*c)).map(|c| c.escape_debug().to_string()) {
        if !missing.contains(&c) {
            missing.push(c);
        }
    }
    if !missing.is_empty() {
        let text = text.escape_debug();
        out.push(
            Diag::error("C038", format!("the text `{text}` cannot be {how}: the font lacks {}", missing.join(" ")))
                .help("it has the letters, digits and signs of ASCII, and \u{b5} \u{3a9} \u{b0} \u{b1}"),
        );
    }
}

/// What a footprint leaves between its own pads and holes is less than `rules` ask for, or
/// the factory: wherever the part goes, it breaks the rule.
fn footprints(f: &Facts, out: &mut Diags) {
    pads(f, out);
    let (b, asked, least) = (&f.d.board, f.d.board.rules, f.d.board.finest());
    let mut found: BTreeMap<(&str, &str), (Vec<PartId>, Tight)> = BTreeMap::new();
    for (id, _) in f.d.real_parts() {
        let def = f.d.def(id);
        for (word, tight) in tightest(f.d, id) {
            found.entry((word, &def.name)).or_insert_with(|| (Vec::new(), tight)).0.push(id);
        }
    }
    for ((word, _), (parts, t)) in found {
        let (asked, least) = match word {
            "clearance" => (asked.clearance_mm, least.clearance_mm),
            "hole-clearance" => (asked.hole_clearance_mm, least.hole_clearance_mm),
            _ => (asked.hole_to_hole_mm, least.hole_to_hole_mm),
        };
        let left = (t.mm * 1000.0 + 1e-6).floor() / 1000.0;
        let names: Vec<&str> = parts.iter().map(|id| f.path(*id)).collect();
        let why = if asked >= t.needs - EPS_MM {
            format!("`{word}` asks for {} mm", short(t.needs))
        } else if word == "clearance" && least > DesignRules::LIMIT.clearance_mm {
            format!("copper of {} um needs {} mm", short(b.copper_um), short(t.needs))
        } else {
            format!("the factory needs {} mm", short(t.needs))
        };
        let thinner = COPPERS_UM.iter().rev().find(|(um, mm)| word == "clearance" && *mm <= left + EPS_MM && *um < b.copper_um);
        let rule = (asked > left + EPS_MM).then(|| format!("`{word} {left}mm` in `rules`"));
        let help = if t.needs > t.factory + EPS_MM && t.factory <= left + EPS_MM {
            format!("write {}: the footprint leaves no more", rule.unwrap_or_default())
        } else if let Some((um, _)) = thinner {
            let rule = rule.map_or(String::new(), |r| format!(" and {r}"));
            format!("write `copper {um}um` in `board`{rule}, or take a part with wider gaps")
        } else {
            "take another footprint or another part".into()
        };
        let text = format!("in {} {} is {} mm from {}, {why}", names.join(", "), t.one, short(t.mm), t.other);
        out.push(f.about(Diag::error("C037", text).help(help), parts[0]));
    }
}

/// Pads and holes that the factory cannot make: said before there is a layout, once for all
/// parts of a kind and all pads that lack the same.
fn pads(f: &Facts, out: &mut Diags) {
    let mut kinds: BTreeMap<(&str, &str), PartId> = BTreeMap::new();
    for (id, _) in f.d.real_parts() {
        kinds.entry((&f.d.def(id).name, &f.d.footprint(id).name)).or_insert(id);
    }
    let mut found: BTreeMap<(PartId, String), (String, usize, f64)> = BTreeMap::new();
    for id in kinds.into_values() {
        for pad in &f.d.footprint(id).pads {
            let Some(fault) = nihilo_geom::pads::fault(pad, &f.d.board) else { continue };
            found.entry((id, fault.what)).or_insert_with(|| (pad_name(pad), 0, fault.must)).1 += 1;
        }
    }
    for ((id, what), (name, count, must)) in found {
        let more = if count > 1 { format!(", and {} more like it", count - 1) } else { String::new() };
        let text = format!("in {} {name}{what}{more}; the factory needs {} mm", f.path(id), short(must));
        let help = "correct the footprint in its package; thinner boards and thinner copper allow finer holes and rings";
        out.push(f.about(Diag::error("C037", text).help(help), id));
    }
}

fn pad_name(p: &Pad) -> String {
    match (&p.num[..], p.kind) {
        ("", PadKind::Npth) => "a hole".to_string(),
        ("", _) => "a pad without number".to_string(),
        (n, _) => format!("pad {n}"),
    }
}

fn short(mm: f64) -> f64 {
    (mm * 1000.0).round() / 1000.0
}

/// Two things of one footprint that are too close to each other.
struct Tight {
    mm: f64,
    needs: f64,
    /// What the factory needs at least.
    factory: f64,
    one: String,
    other: String,
}

/// For every rule that the footprint of a part breaks by itself, the narrowest place.
fn tightest(d: &Design, id: PartId) -> BTreeMap<&'static str, Tight> {
    let (asked, least) = (d.board.rules, d.board.finest());
    let here = Placement { part: id, x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, face: Face::Top };
    let pads = &d.footprint(id).pads;
    let copper: Vec<Option<Shape>> = pads.iter().map(|p| (p.kind != PadKind::Npth).then(|| place::pad(&here, p))).collect();
    let holes: Vec<Option<Shape>> = pads.iter().map(|p| place::hole(&here, p)).collect();
    let related = |a: &Pad, b: &Pad| {
        let same = |x: Option<usize>, y: Option<usize>| x.is_some() && x == y;
        same(d.pad_net(id, a), d.pad_net(id, b)) || same(d.pad_pin(id, a).map(|r| r.pin), d.pad_pin(id, b).map(|r| r.pin))
    };
    let mut out: BTreeMap<&'static str, Tight> = BTreeMap::new();
    let mut add = |word, mm: f64, (rule, factory): (f64, f64), one: String, other: String| {
        let needs = rule.max(factory);
        if mm < needs - EPS_MM && out.get(word).is_none_or(|t| mm < t.mm) {
            out.insert(word, Tight { mm, needs, factory, one, other });
        }
    };
    for (i, a) in pads.iter().enumerate() {
        for (k, b) in pads.iter().enumerate().skip(i + 1) {
            if let (Some(x), Some(y)) = (&holes[i], &holes[k]) {
                let rule = (asked.hole_to_hole_mm, least.hole_to_hole_mm);
                add("hole-to-hole", x.distance(y), rule, pad_name(a), pad_name(b));
            }
            if related(a, b) {
                continue;
            }
            let surface = a.kind == PadKind::Smd && b.kind == PadKind::Smd;
            let factory = if surface { least.clearance_mm.max(DesignRules::PAD_TO_PAD_MM) } else { least.clearance_mm };
            if let (Some(x), Some(y)) = (&copper[i], &copper[k]) {
                add("clearance", x.distance(y), (asked.clearance_mm, factory), pad_name(a), pad_name(b));
            }
            // A plated hole has its pad around it, which has been looked at.
            for ((p, shape), (q, hole)) in [((a, &copper[i]), (b, &holes[k])), ((b, &copper[k]), (a, &holes[i]))] {
                if let (Some(x), Some(y), PadKind::Npth) = (shape, hole, q.kind) {
                    let rule = (asked.hole_clearance_mm, least.hole_clearance_mm);
                    add("hole-clearance", x.distance(y), rule, pad_name(p), pad_name(q));
                }
            }
        }
    }
    out
}

/// The areas that parts need against the area there is.
fn fill(f: &Facts, out: &mut Diags) {
    let b = &f.d.board;
    let mut needed = [0.0; 2];
    for (id, _) in f.d.real_parts() {
        let fp = f.d.footprint(id);
        let own = place::face(f.d, id);
        needed[own.index()] += fp.courtyard.width() * fp.courtyard.height();
        // Holes need their room on the other side, too.
        let through = fp.pads.iter().filter(|p| p.kind != PadKind::Smd);
        let around = 2.0 * place::excess_mm(b);
        let room = |p: &Pad| (p.w + around) * (p.h + around);
        needed[own.other().index()] += through.map(room).sum::<f64>();
    }
    let holes: f64 = b.holes.iter().map(|h| h.keepout_mm.powi_(2) * std::f64::consts::FRAC_PI_4).sum();
    let cut: f64 = place::gone(b).iter().map(|c| nihilo_geom::area(&[c.polygon(0.01).into()])).sum();
    let usable = b.width_mm * b.height_mm - holes - cut;
    for (side, area) in [("top", needed[0]), ("bottom", needed[1])] {
        let fill = area / usable;
        let text = format!("the parts on the {side} take {:.0} % of the board", 100.0 * fill);
        if fill > 1.0 {
            out.push(Diag::error("C031", text).at_opt(f.d.said(&["size", "board"])).help("enlarge `size` in `board`"));
        } else if fill > 0.75 {
            out.push(
                Diag::warning("C031", text).at_opt(f.d.said(&["size", "board"])).help("routing will be hard; consider a larger board"),
            );
        }
    }
}

/// Parts whose place the source gives must have room there.
fn fixed(f: &Facts, out: &mut Diags) {
    let placed: Vec<Placement> = f.d.real_parts().filter_map(|(id, _)| place::fixed(f.d, id)).collect();
    let room = |id: PartId| {
        let at = placed.iter().find(|p| p.part == id).expect("only placed parts clash");
        let r = place::Footing::new(f.d, at).room();
        let round = |x: f64| (x * 100.0).round() / 100.0;
        serde_json::json!({ "x0": round(r.min.0), "y0": round(r.min.1), "x1": round(r.max.0), "y1": round(r.max.1) })
    };
    let spans = |id: PartId| {
        let r = room(id);
        format!("{} takes x {}..{} mm, y {}..{} mm", f.path(id), r["x0"], r["x1"], r["y0"], r["y1"])
    };
    for (a, b, clash) in place::clashes(f.d, &placed) {
        if let (None, place::Clash::Outline, Some(inside)) = (b, clash, place::short_of_edge(f.d, a)) {
            let (name, wanted) = (f.path(a), f.d.board.rules.edge_mm);
            let text =
                format!("the pads of {name} end {inside} mm inside the edge it reaches over, and `edge` in `rules` wants {wanted} mm");
            let help = format!("write `edge {inside}mm` or less in `rules`, or take a socket whose pads lie deeper");
            out.push(f.about(Diag::error("C035", text), a).help(help).data(serde_json::json!({ "inside_mm": inside, "edge_mm": wanted })));
            continue;
        }
        let mut data = serde_json::Map::from_iter([(f.path(a).to_string(), room(a))]);
        if b.is_none()
            && clash == place::Clash::Outline
            && let Some(at) = placed.iter().find(|p| p.part == a)
            && let Some(radius) = fitting_corner(f.d, at)
        {
            let (name, corner) = (f.path(a), f.d.board.corner_mm);
            let text = format!("{name} fits between the edges of the board, but not into its rounded corner of {corner} mm");
            let help = format!(
                "write `corner {radius}mm` or less in `board`, or move it: {}; its pads keep the `edge` of `rules`, {} mm, from the rounding, too",
                spans(a),
                f.d.board.rules.edge_mm
            );
            out.push(f.about(Diag::error("C035", text), a).help(help).data(serde_json::json!({ "corner_mm": corner, "fits_mm": radius })));
            continue;
        }
        let (d, there) = match b {
            Some(b) => {
                data.insert(f.path(b).to_string(), room(b));
                let mut there = spans(b);
                if clash == place::Clash::Through {
                    there += &come_out(f, &placed, a, b);
                }
                (Diag::error("C035", format!("{} and {} {clash}", f.path(a), f.path(b))).about(f.path(b)), there)
            }
            None => (Diag::error("C035", format!("{} {clash}", f.path(a))), board(f.d, clash, &mut data)),
        };
        out.push(f.about(d, a).help(format!("change their `place`: {}, {there}", spans(a))).data(data.into()));
    }
    for (at, why) in placed.iter().filter_map(|p| Some((p, place::shut(f.d, p)?))) {
        let name = f.path(at.part);
        let text = format!("{name} stands where the source puts it and has to reach through an edge of the board but {why}");
        let round = |x: f64| (x * 10.0).round() / 10.0;
        // The edge it is closest to.
        let b = &f.d.board;
        let sides = [
            ("left", at.x_mm, at.y_mm),
            ("right", b.width_mm - at.x_mm, at.y_mm),
            ("bottom", at.y_mm, at.x_mm),
            ("top", b.height_mm - at.y_mm, at.x_mm),
        ];
        let (side, _, along) = sides.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).expect("a board has four sides");
        let help =
            format!("write `place {name} edge` and the side, `edge {side} at {}mm`, or leave the place to the compiler", round(along));
        let inside = if let place::Shut::Inside(mm) = why { Some(mm) } else { None };
        out.push(f.about(Diag::error("C035", text), at.part).help(help).data(serde_json::json!({ "inside_mm": inside })));
    }
}

/// The holes of each of two parts that come out where the other stands.
fn come_out(f: &Facts, placed: &[Placement], a: PartId, b: PartId) -> String {
    let at = |id: PartId| placed.iter().find(|p| p.part == id).expect("only placed parts clash");
    let near = 2.0 * place::excess_mm(&f.d.board);
    let one = |(of, other): (PartId, PartId)| {
        let stands = place::Footing::new(f.d, at(other)).room();
        let pads = f.d.footprint(of).pads.iter().filter(|p| p.kind != PadKind::Smd).map(|p| (at(of).apply((p.x, p.y)), p.w.max(p.h) / 2.0));
        let in_there = pads.filter(|((x, y), r)| {
            let r = r + near;
            x + r > stands.min.0 && x - r < stands.max.0 && y + r > stands.min.1 && y - r < stands.max.1
        });
        let all: Vec<String> = in_there.map(|((x, y), _)| format!("({x:.2}, {y:.2})")).collect();
        (!all.is_empty()).then(|| format!("; {} has holes there at {} mm", f.path(of), all.join(", ")))
    };
    [(a, b), (b, a)].into_iter().filter_map(one).collect()
}

/// The largest rounding with which a part has room where it stands, in tenths of a millimetre, if only
/// the rounding is in its way.
fn fitting_corner(d: &Design, at: &Placement) -> Option<f64> {
    let mut square = d.clone();
    let mut fits = |tenths: u32| {
        square.board.corner_mm = f64::from(tenths) / 10.0;
        place::Footing::new(&square, at).clash_with_board(&square).is_none()
    };
    let most = (d.board.corner_mm * 10.0).ceil() as u32;
    (0..most).rev().find(|t| fits(*t)).map(|t| f64::from(t) / 10.0)
}

/// What of the board is in the way of parts, and where.
fn board(d: &Design, clash: place::Clash, data: &mut serde_json::Map<String, serde_json::Value>) -> String {
    let b = &d.board;
    if clash == place::Clash::Cutout {
        let all: Vec<String> = b.cutouts.iter().map(|c| format!("{} x {} mm at {}, {} mm", c.w_mm, c.h_mm, c.x_mm, c.y_mm)).collect();
        return format!("what is cut out has {}", all.join(", "));
    }
    if clash == place::Clash::Loose {
        let one = |l: &LooseBody| {
            let side = if l.side == Face::Bottom { "below" } else { "above" };
            let (from, to) = (l.above_mm, l.top_mm());
            format!("{} lies at {}, {} mm from {from} to {to} mm {side} the board", l.name, l.x_mm, l.y_mm)
        };
        let all: Vec<String> = b.bodies.iter().map(one).collect();
        let room = "of air belong between; over an opening for light, air, sound or a finger nothing lies";
        return format!("{}, and {} mm {room}", all.join(", "), place::AIR_MM);
    }
    if clash == place::Clash::Outline && !b.outline.is_empty() {
        let all: Vec<String> = b.outline.iter().map(|c| format!("({}, {})", c.x_mm, c.y_mm)).collect();
        return format!("the board has its corners at {} mm", all.join(", "));
    }
    if clash != place::Clash::Screw {
        return format!("the board has {} x {} mm", b.width_mm, b.height_mm);
    }
    data.insert("screws".into(), b.holes.iter().map(|h| serde_json::json!([h.x_mm, h.y_mm, h.keepout_mm])).collect());
    let all: Vec<String> = b.holes.iter().map(|h| format!("({}, {})", h.x_mm, h.y_mm)).collect();
    let across = b.holes.iter().map(|h| h.keepout_mm).fold(0.0, f64::max);
    format!("each screw a circle of {across} mm, at {} mm", all.join(", "))
}

/// A part without a `body` counts as flat, and the enclosure is as high as its parts.
fn heights(f: &Facts, out: &mut Diags) {
    let unknown = |id: &PartId| f.d.body(*id).size_mm.2 <= 0.0 && !f.d.is_bare(*id);
    let parts: Vec<PartId> = f.d.real_parts().map(|(id, _)| id).filter(unknown).collect();
    let (Some(first), true) = (parts.first(), f.d.enclosure.is_some()) else { return };
    let names: Vec<&str> = parts.iter().map(|id| f.path(*id)).collect();
    let text = format!("the height of {} is not known, so the enclosure may be too low", names.join(", "));
    let help = "add `body WIDTH x DEPTH x HEIGHT` to the part in its package, as its datasheet draws it";
    out.push(f.about(Diag::warning("C039", text).help(help), *first));
}

/// A body far above the board whose leads, straight up from their holes, pass beside it. Leads of a resistor
/// that lies a little above the board do that as well, so only a body higher up than its leads are beside it
/// is told of.
fn hanging(f: &Facts, out: &mut Diags) {
    let mut told: Vec<&str> = Vec::new();
    for (id, _) in f.d.real_parts() {
        let (name, body) = (f.d.def(id).name.as_str(), f.d.body(id));
        let ((x, y, low), (w, h, height)) = (body.offset_mm, body.size_mm);
        if height <= 0.0 || told.contains(&name) {
            continue;
        }
        let beside = |p: &Pad| {
            let hole = p.drill.unwrap_or((0.0, 0.0));
            ((p.x - x).abs() - (w + hole.0) / 2.0).max((p.y - y).abs() - (h + hole.1) / 2.0)
        };
        let leads = f.d.footprint(id).pads.iter().filter(|p| p.kind == PadKind::Tht).map(beside);
        let Some(gap) = leads.max_by(f64::total_cmp).filter(|gap| *gap > 0.0 && low > *gap) else { continue };
        told.push(name);
        let text = format!(
            "the body of {} hangs {low} mm above the board, and a lead that goes straight up passes {gap:.1} mm beside it",
            f.path(id)
        );
        let help = format!(
            "compare `body` and the pads of {name} with the drawing in its datasheet: the body may be wider, lower or elsewhere \
             (`at X Y ABOVE`); if its leads are bent there, all is well"
        );
        out.push(f.about(Diag::note("C075", text).help(help), id));
    }
}

fn size(f: &Facts, out: &mut Diags) {
    let Some(limit) = f.d.limits.size_mm.filter(|_| f.d.is_too_large()) else { return };
    let through: Vec<&str> = f.d.out_of_walls_mm().iter().map(|o| f.path(o.0)).collect();
    let what = match f.d.enclosure {
        Some(_) if !through.is_empty() => format!("enclosure with {}, which stands out of its walls,", through.join(" and ")),
        Some(_) if f.d.stands_out_mm() > 0.0 => "enclosure with what stands out of its lid".into(),
        Some(_) => "enclosure".into(),
        None => "board with its parts".to_string(),
    };
    let outer = f.d.size_mm();
    // Rounded to a tenth, a little too much would look like enough.
    let show = |(x, y, z): (f64, f64, f64)| [x, y, z].map(|v| format!("{}", (v * 1000.0).round() / 1000.0)).join(" x ");
    let mut d = Diag::error("C032", format!("the {what} becomes {} mm, the limit is {} mm", show(outer), show(limit)));
    let mut turned = (*f.d).clone();
    turned.limits.size_mm = Some((limit.1, limit.0, limit.2));
    if let Some((id, out_mm)) = f.d.highest_shaft_mm().filter(|_| outer.2 > limit.2) {
        let of = if f.d.enclosure.is_some() { "outside of the case" } else { "above the board" };
        let help =
            format!("the shaft of {} ends {out_mm:.1} mm {of}, and nothing stands out farther: take one with a shorter shaft", f.path(id));
        d = f.about(d.help(help), id);
    } else if let Some(name) = f.d.highest().filter(|_| outer.2 > limit.2) {
        d = d.help(format!("nothing stands higher than {name}"));
        if let Some(id) = f.d.part_by_path(name) {
            d = f.about(d, id);
        }
    } else if !turned.is_too_large() {
        let help = "turned by 90 degrees it fits, and nobody turns it for you: `size` in `limits` is width x depth x height as the board \
                    lies, so swap the first two there";
        d = d.help(help);
    }
    out.push(d);
}

fn enclosure(f: &Facts, out: &mut Diags) {
    let (d, b) = (f.d, &f.d.board);
    let Some(e) = &d.enclosure else { return };
    if b.holes.len() < 2 {
        let n = if b.holes.is_empty() { "no screw holds" } else { "one screw alone does not hold" };
        out.push(Diag::error("C036", format!("{n} board and enclosure together")).help("add `screws \"M2.5\" inset 3.5mm` to `board`"));
    }
    let reach = |id: PartId| if d.is_below(id) { d.body(id).top_mm() } else { d.body(id).leads_mm - b.thickness_mm };
    let deepest = d.real_parts().map(|(id, _)| (id, reach(id))).max_by(|a, b| a.1.total_cmp(&b.1));
    // Or it is something that lies below the board.
    let deepest = deepest.filter(|x| x.1 >= d.stack().below_mm);
    for t in troubles(d) {
        let diag = match (t.reason, deepest) {
            // It has been told.
            (Reason::Screws, _) => continue,
            (Reason::Below, Some((id, mm))) if mm > 0.0 => {
                let text = format!(
                    "{} reaches {mm:.1} mm below the board and needs {AIR_MM} mm of air, the enclosure leaves {:.1} mm",
                    f.path(id),
                    e.below_mm
                );
                let help = format!("write `below {:.1}mm` in `enclosure`", (10.0 * mm).ceil() / 10.0 + 0.5);
                f.about(Diag::error("C034", text).help(help), id)
            }
            (Reason::StandsOut(id), _) => f.about(Diag::error("M001", t.message).help(t.help), id),
            _ => Diag::error("M001", t.message).help(t.help),
        };
        out.push(diag);
    }
}
