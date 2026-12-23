//! Can it be bought, at the price and for the conditions asked for?

use crate::facts::Facts;
use nihilo_ir::*;

pub fn check(f: &Facts, out: &mut Diags) {
    let limits = &f.d.limits;
    let mut total = 0.0;
    let mut unknown = Vec::new();
    for (id, p) in f.d.real_parts() {
        let def = f.d.def(id);
        if def.class == PartClass::TestPoint {
            continue;
        }
        if p.source.mpn.is_empty() {
            out.push(f.about(Diag::warning("C041", format!("{} has no part number and cannot be ordered", p.path)), id));
        }
        match p.source.lifecycle {
            Lifecycle::Active => {}
            Lifecycle::NotRecommended => out.push(
                f.about(Diag::warning("C040", format!("{} ({}) is not recommended for new designs", p.path, p.source.mpn)), id),
            ),
            Lifecycle::Obsolete => out.push(
                f.about(Diag::error("C040", format!("{} ({}) is no longer made", p.path, p.source.mpn)), id)
                    .help("choose a current part"),
            ),
        }
        match p.source.unit_price(limits.quantity) {
            Some(usd) => total += usd,
            None => unknown.push(p.path.as_str()),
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
        if total > max {
            out.push(
                Diag::error("C043", format!("the parts alone cost {total:.2} USD at {} pieces, the limit is {max:.2} USD", limits.quantity))
                    .data(serde_json::json!({ "parts_usd": total, "limit_usd": max })),
            );
        }
        if !unknown.is_empty() {
            let mut d = Diag::warning("C041", format!("{} parts have no price, so the cost limit is not proven", unknown.len()));
            for u in unknown {
                d = d.about(u);
            }
            out.push(d);
        }
    }
    match (f.d.mcu(), f.d.firmware.sources.is_empty()) {
        (Some(id), true) => out.push(
            f.about(Diag::warning("C050", format!("{} has no firmware", f.path(id))), id)
                .help("list its C files under `firmware` in nihilo.toml"),
        ),
        (None, false) => out.push(Diag::error("C050", "there is firmware but no microcontroller to run it")),
        _ => {}
    }
    let mcus: Vec<PartId> = f.d.real_parts().map(|(id, _)| id).filter(|&id| f.d.def(id).class == PartClass::Mcu).collect();
    if let [_, second, ..] = mcus[..] {
        out.push(
            f.about(Diag::error("C050", "only one microcontroller per device is supported"), second)
                .help("split the design into several devices and simulate them with `nodes`"),
        );
    }
}
