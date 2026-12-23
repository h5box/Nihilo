//! Space: does everything fit on the board, and the board into its enclosure?

use crate::facts::Facts;
use nihilo_geom::place;
use nihilo_ir::*;

pub fn check(f: &Facts, out: &mut Diags) {
    let rules = f.d.board.rules.named().into_iter().zip(DesignRules::LIMIT.named());
    for ((word, ours), (_, limit)) in rules.filter(|((_, ours), (_, limit))| ours < limit) {
        out.push(
            Diag::error("C037", format!("`{word} {ours}mm` is finer than a factory can make it, {limit} mm at best"))
                .help("correct `rules` in `board`"),
        );
    }
    fill(f, out);
    fixed(f, out);
    enclosure(f, out);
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

/// The areas that parts need against the area there is.
fn fill(f: &Facts, out: &mut Diags) {
    let b = &f.d.board;
    let mut needed = [0.0; 2];
    for (id, _) in f.d.real_parts() {
        let fp = f.d.footprint(id);
        let own = place::layer(f.d, id);
        needed[own.index()] += fp.courtyard.width() * fp.courtyard.height();
        // Holes need their room on the other side, too.
        let through = fp.pads.iter().filter(|p| p.kind != PadKind::Smd);
        let room = |p: &Pad| (p.w + 2.0 * place::EXCESS_MM) * (p.h + 2.0 * place::EXCESS_MM);
        needed[own.other().index()] += through.map(room).sum::<f64>();
    }
    let holes: f64 = b.holes.iter().map(|h| h.keepout_mm.powi(2) * std::f64::consts::FRAC_PI_4).sum();
    let usable = b.width_mm * b.height_mm - holes;
    for (side, area) in [("top", needed[0]), ("bottom", needed[1])] {
        let fill = area / usable;
        let text = format!("the parts on the {side} take {:.0} % of the board", 100.0 * fill);
        if fill > 1.0 {
            out.push(Diag::error("C031", text).help("enlarge `size` in `board`"));
        } else if fill > 0.75 {
            out.push(Diag::warning("C031", text).help("routing will be hard; consider a larger board"));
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
    for (a, b, clash) in place::clashes(f.d, &placed) {
        let mut data = serde_json::Map::from_iter([(f.path(a).to_string(), room(a))]);
        let d = match b {
            Some(b) => {
                data.insert(f.path(b).to_string(), room(b));
                Diag::error("C035", format!("{} and {} {clash}", f.path(a), f.path(b))).about(f.path(b))
            }
            None => Diag::error("C035", format!("{} {clash}", f.path(a))),
        };
        out.push(f.about(d, a).help("change their `place`; `data` holds the room each takes, in mm").data(data.into()));
    }
}

fn enclosure(f: &Facts, out: &mut Diags) {
    let (d, b) = (f.d, &f.d.board);
    let (Some(e), Some(outer)) = (&d.enclosure, d.outer_mm()) else { return };
    if b.holes.len() < 2 {
        let n = if b.holes.is_empty() { "no screw holds" } else { "one screw alone does not hold" };
        out.push(Diag::error("C036", format!("{n} board and enclosure together")).help("add `screws \"M2.5\" inset 3.5mm` to `board`"));
    }
    if let Some(limit) = d.limits.size_mm
        && (outer.0 > limit.0 || outer.1 > limit.1 || outer.2 > limit.2)
    {
        let show = |(x, y, z): (f64, f64, f64)| format!("{x:.1} x {y:.1} x {z:.1} mm");
        out.push(Diag::error("C032", format!("the enclosure becomes {}, the limit is {}", show(outer), show(limit))));
    }
    let reach = |id: PartId| if d.is_below(id) { d.body(id).top_mm() } else { d.body(id).leads_mm - b.thickness_mm };
    let deepest = d.real_parts().map(|(id, _)| (id, reach(id))).max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((id, mm)) = deepest
        && mm > e.below_mm
    {
        out.push(
            f.about(
                Diag::error(
                    "C034",
                    format!("{} reaches {mm:.1} mm below the board, the enclosure leaves {:.1} mm", f.path(id), e.below_mm),
                ),
                id,
            )
            .help(format!("write `below {:.1}mm` in `enclosure`", (10.0 * mm).ceil() / 10.0 + 0.5)),
        );
    }
}
