//! Can it be bought, at the price and for the conditions asked for?

use crate::facts::Facts;
use nihilo_ir::*;

pub fn check(f: &Facts, out: &mut Diags) {
    let limits = &f.d.limits;
    for (id, p) in f.d.delivered_parts() {
        let def = f.d.def(id);
        if def.class == PartClass::TestPoint {
            // Bare copper: the bill of materials has no line for it.
            if !p.source.mpn.is_empty() || !p.source.price_usd.is_empty() {
                let text = format!("{} is a test point, which nobody buys: its price and its part number count nowhere", p.path);
                out.push(
                    f.about(Diag::warning("C041", text), id)
                        .help("if it is something to buy give its part another class, like `connector`"),
                );
            }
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
            }
        }
    }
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
