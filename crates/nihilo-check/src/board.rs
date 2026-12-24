//! Space: does everything fit on the board, and the board into its enclosure?

use crate::facts::Facts;
use nihilo_geom::{font, place};
use nihilo_ir::*;

pub fn check(f: &Facts, out: &mut Diags) {
    rules(&f.d.board, out);
    texts(&f.d.board, out);
    fill(f, out);
    fixed(f, out);
    size(f, out);
    enclosure(f, out);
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

/// Nothing finer than the factory can make, which depends on copper and thickness.
fn rules(b: &BoardSpec, out: &mut Diags) {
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
        let limit = rounded_up(limit);
        let rule = if word == "drill" {
            format!("via {}mm drill {limit}mm", rounded_up(b.rules.via_mm.max(limit + 0.1)))
        } else {
            format!("{word} {limit}mm")
        };
        out.push(
            Diag::error("C037", format!("`{word} {ours}mm` is finer than a factory can make it{of}, {limit} mm at best"))
                .help(format!("write `rules {{ {rule} }}` in `board`")),
        );
    }
}

/// Characters that the font of the silkscreen lacks would come back from the factory as
/// empty boxes.
fn texts(b: &BoardSpec, out: &mut Diags) {
    for t in &b.texts {
        let mut missing: Vec<String> = Vec::new();
        for c in t.text.chars().filter(|c| !font::has(*c)).map(|c| c.escape_debug().to_string()) {
            if !missing.contains(&c) {
                missing.push(c);
            }
        }
        if !missing.is_empty() {
            let text = t.text.escape_debug();
            out.push(
                Diag::error("C038", format!("the text `{text}` cannot be printed: the font lacks {}", missing.join(" ")))
                    .help("it has the letters, digits and signs of ASCII, and \u{b5} \u{3a9} \u{b0} \u{b1}"),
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
        let (d, there) = match b {
            Some(b) => {
                data.insert(f.path(b).to_string(), room(b));
                (Diag::error("C035", format!("{} and {} {clash}", f.path(a), f.path(b))).about(f.path(b)), spans(b))
            }
            None => (Diag::error("C035", format!("{} {clash}", f.path(a))), board(f.d, clash, &mut data)),
        };
        out.push(f.about(d, a).help(format!("change their `place`: {}, {there}", spans(a))).data(data.into()));
    }
}

/// What of the board is in the way of parts, and where.
fn board(d: &Design, clash: place::Clash, data: &mut serde_json::Map<String, serde_json::Value>) -> String {
    let b = &d.board;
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
    let unknown = |id: &PartId| f.d.body(*id).size_mm.2 <= 0.0 && f.d.def(*id).class != PartClass::TestPoint;
    let parts: Vec<PartId> = f.d.real_parts().map(|(id, _)| id).filter(unknown).collect();
    let (Some(first), true) = (parts.first(), f.d.enclosure.is_some()) else { return };
    let names: Vec<&str> = parts.iter().map(|id| f.path(*id)).collect();
    let text = format!("the height of {} is not known, so the enclosure may be too low", names.join(", "));
    let help = "add `body WIDTH x DEPTH x HEIGHT` to the part in its package, as its datasheet draws it";
    out.push(f.about(Diag::warning("C039", text).help(help), *first));
}

fn size(f: &Facts, out: &mut Diags) {
    let Some(limit) = f.d.limits.size_mm.filter(|_| f.d.is_too_large()) else { return };
    let (outer, what) = (f.d.size_mm(), if f.d.enclosure.is_some() { "enclosure" } else { "board with its parts" });
    // Rounded to a tenth, a little too much would look like enough.
    let show = |(x, y, z): (f64, f64, f64)| [x, y, z].map(|v| format!("{}", (v * 1000.0).round() / 1000.0)).join(" x ");
    let mut d = Diag::error("C032", format!("the {what} becomes {} mm, the limit is {} mm", show(outer), show(limit)));
    if let Some(id) = f.d.tallest().filter(|_| outer.2 > limit.2) {
        d = f.about(d.help(format!("nothing stands higher than {}", f.path(id))), id);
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
