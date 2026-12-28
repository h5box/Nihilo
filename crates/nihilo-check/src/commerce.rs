//! Can it be bought, at the price and for the conditions asked for?

use crate::facts::Facts;
use nihilo_ir::*;

pub fn check(f: &Facts, out: &mut Diags) {
    let limits = &f.d.limits;
    for (id, p) in f.d.delivered_parts() {
        let def = f.d.def(id);
        if f.d.is_bare(id) {
            continue;
        }
        if p.source.mpn.is_empty() && !p.source.owned {
            out.push(f.about(Diag::warning("C041", format!("{} has no part number and cannot be ordered", p.path)), id));
        }
        match p.source.lifecycle {
            _ if p.source.owned => {}
            Lifecycle::Active => {}
            Lifecycle::NotRecommended => {
                out.push(f.about(Diag::warning("C040", format!("{} ({}) is not recommended for new designs", p.path, p.source.mpn)), id))
            }
            Lifecycle::Obsolete => out.push(
                f.about(Diag::error("C040", format!("{} ({}) is no longer made", p.path, p.source.mpn)), id).help("choose a current part"),
            ),
        }
        if p.source.fitting.is_some() && f.d.fitted_by_factory(id) {
            let bought = if def.accessories.is_empty() { "" } else { ", and its accessory is bought all the same" };
            let text = format!("the assembler solders {}: nobody reads its `fitting`{bought}", p.path);
            let help = "write `by-hand` in its `source` if a person is to solder it, or leave `fitting` out";
            out.push(f.about(Diag::warning("C044", text), id).help(help));
        }
        // A button and a crystal do the same either way round, and so do two legs, but for a diode's.
        let one_way = || p.elements.iter().filter(|e| e.kind == ElementKind::Diode).count() == 1;
        let turns =
            matches!(def.class, PartClass::Switch | PartClass::Crystal) || !f.d.has_direction(id) || (def.pins.len() < 3 && !one_way());
        let unmarked = || f.d.footprint(id).pin1_mark.is_none() && f.d.footprint(id).edge.is_none();
        if def.on_board() && !turns && unmarked() && f.d.fits_turned(id) {
            let text = format!("{} lies on its pads turned round as well, and nothing on the board says which way is right", p.path);
            let help = "its footprint needs `pin1 X Y`, where the dot is printed: beside the pad with the mark of the case";
            out.push(f.about(Diag::warning("C045", text), id).help(help));
        }
        if let Some(r) = def.ratings.ambient_c {
            let a = limits.ambient_c;
            if a.min < r.min || a.max > r.max {
                out.push(
                    f.about(
                        Diag::error(
                            "C042",
                            format!("{} works at {}, the device must at {}", p.path, r.show(Unit::Celsius), a.show(Unit::Celsius)),
                        ),
                        id,
                    )
                    .help("choose a wider temperature grade or narrow `ambient` in `limits`"),
                );
            } else if p.inferred.is_some() && a.max + BOARD_WARMS_K > r.max {
                // Nobody has chosen it, so nobody has looked.
                let text = format!(
                    "{}, which was added, bears {}: with {} around the device {:.0} K are left for what the board warms",
                    p.path,
                    format_si(r.max, Unit::Celsius),
                    format_si(a.max, Unit::Celsius),
                    r.max - a.max,
                );
                let help = "the catalog has none that bears more: keep what gets warm away from it, or narrow `ambient` in `limits`";
                out.push(f.about(Diag::warning("C042", text), id).help(help));
            }
        }
    }
    last_in_the_oven(f, out);
    if let Some(max) = limits.cost_usd {
        let pieces = limits.judged_pieces();
        let bom = f.d.bom(pieces);
        let total = bom.iter().filter_map(|l| l.usd).sum::<f64>() / f64::from(pieces.max(1));
        if total > max {
            out.push(
                Diag::error("C043", format!("the parts alone cost {total:.2} USD at {} pieces, the limit is {max:.2} USD", pieces))
                    .at_opt(f.d.said(&["cost"]))
                    .data(serde_json::json!({ "parts_usd": total, "limit_usd": max })),
            );
        }
        let unknown: Vec<&str> = bom.iter().filter(|l| l.usd.is_none()).flat_map(|l| &l.refdes).map(String::as_str).collect();
        if !unknown.is_empty() {
            let names = unknown.join(", ");
            out.push(
                Diag::warning("C041", format!("no price is known for {names}, so the cost limit is not proven"))
                    .at_opt(f.d.said(&["cost"])),
            );
        }
    }
    for id in f.d.mcus().filter(|id| f.d.firmware_of(*id).is_none()) {
        let help = if f.d.mcus().count() == 1 {
            "list its C files under `firmware` in nihilo.toml".to_string()
        } else {
            format!("list its C files in nihilo.toml: `[firmware.{}]` with `sources = [..]`", f.path(id))
        };
        out.push(f.about(Diag::warning("C050", format!("{} has no firmware", f.path(id))), id).help(help));
    }
}

/// Only one side of a board can be the last to go through the oven.
fn last_in_the_oven(f: &Facts, out: &mut Diags) {
    let on = |face: Face, which: &[Handling]| {
        let wants = |id: &PartId| f.d.parts[*id].source.handling.iter().any(|h| which.contains(h));
        f.d.delivered_parts().map(|(id, _)| id).filter(|id| f.d.fitted_by_factory(*id) && f.d.face_of(*id) == face).find(wants)
    };
    let both = |which: &[Handling]| Some((on(Face::Top, which)?, on(Face::Bottom, which)?));
    if let Some((above, below)) = both(&[Handling::Once]) {
        let text = format!("{} and {} bear the oven once and are on different sides of the board", f.path(above), f.path(below));
        let help = format!(
            "one of the sides goes through it twice: place both on the same side, `place {} bottom` or none of them",
            f.path(above)
        );
        out.push(f.about(Diag::error("C046", text), below).help(help));
    } else if let Some((above, below)) = both(&[Handling::Once, Handling::Last]) {
        let text = format!(
            "{} and {} both belong into the last pass through the oven, on different sides of the board",
            f.path(above),
            f.path(below)
        );
        let help = "place both on the same side; else the one on the side that comes first takes up what the second pass gives off";
        out.push(f.about(Diag::warning("C046", text), below).help(help));
    }
}
