//! What to buy.

use crate::{BomLine, Design, PartClass};
use std::collections::BTreeMap;

impl Design {
    /// Everything that has to be bought to build `devices` devices, one line per
    /// orderable component. Test points are bare copper and not listed.
    pub fn bom(&self, devices: u32) -> Vec<BomLine> {
        // The assembler buys what it fits, somebody else what is fitted by hand.
        let mut lines: BTreeMap<(bool, String, String, String), BomLine> = BTreeMap::new();
        let mut add = |refdes: String, pieces: u32, line: BomLine| {
            // Without a part number, only equals in type and value are the same.
            let what = if line.source.mpn.is_empty() { format!("{} {:?}", line.description, line.value) } else { String::new() };
            let l = lines.entry((line.source.by_hand, line.source.maker.clone(), line.source.mpn.clone(), what)).or_insert(line);
            l.refdes.push(refdes);
            l.count += pieces;
        };
        for (id, p) in self.delivered_parts() {
            let def = self.def(id);
            if def.class == PartClass::TestPoint {
                continue;
            }
            let own = BomLine {
                value: p.value,
                description: def.brief.clone(),
                footprint: if def.on_board() { self.footprint(id).name.clone() } else { String::new() },
                source: p.source.clone(),
                ..Default::default()
            };
            add(p.refdes.clone(), 1, own);
            for (i, a) in def.accessories.iter().enumerate() {
                let line = BomLine { description: a.brief.clone(), source: a.source.clone(), ..Default::default() };
                add(format!("{}-{}", p.refdes, i + 1), a.count, line);
            }
        }
        let mut lines: Vec<BomLine> = lines.into_values().collect();
        for l in &mut lines {
            l.refdes.sort_by_key(|r| natural(r));
            l.buy = l.source.buy(l.count.saturating_mul(devices));
            l.unit_usd = l.source.unit_price(l.buy);
            l.usd = l.unit_usd.map(|u| u * f64::from(l.buy));
        }
        lines.sort_by_key(|l| natural(&l.refdes[0]));
        lines
    }

    /// Price of the parts of one device, when every price is known.
    pub fn parts_usd(&self, devices: u32) -> Option<f64> {
        let all: Option<f64> = self.bom(devices).iter().map(|l| l.usd).sum();
        // The sum of nothing is -0.0.
        Some(all? / f64::from(devices.max(1)) + 0.0)
    }
}

/// Sorts `R2` before `R10`.
pub fn natural(refdes: &str) -> (String, u64) {
    let digits = refdes.find(|c: char| c.is_ascii_digit()).unwrap_or(refdes.len());
    (refdes[..digits].to_string(), refdes[digits..].parse().unwrap_or(0))
}
