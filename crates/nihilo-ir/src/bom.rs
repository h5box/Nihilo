//! What to buy.

use crate::{BomLine, Design, PartClass, PartId};
use std::collections::BTreeMap;

impl Design {
    /// Everything that has to be bought, one line per orderable component,
    /// priced for `devices` devices. Test points are bare copper and not listed.
    pub fn bom(&self, devices: u32) -> Vec<BomLine> {
        let mut groups: BTreeMap<(String, String, String), Vec<PartId>> = BTreeMap::new();
        for (id, p) in self.real_parts() {
            let def = self.def(id);
            if def.class == PartClass::TestPoint {
                continue;
            }
            // Without a part number, only equals in type and value are the same.
            let anonymous = if p.source.mpn.is_empty() {
                format!("{} {}", def.name, p.value.map(|v| v.to_string()).unwrap_or_default())
            } else {
                String::new()
            };
            groups.entry((p.source.maker.clone(), p.source.mpn.clone(), anonymous)).or_default().push(id);
        }
        let mut lines: Vec<BomLine> = Vec::new();
        for ids in groups.into_values() {
            let p = &self.parts[ids[0]];
            let count = ids.len() as u32;
            let mut refdes: Vec<String> = ids.iter().map(|&id| self.parts[id].refdes.clone()).collect();
            refdes.sort_by_key(|r| natural(r));
            lines.push(BomLine {
                refdes,
                value: p.value,
                description: self.def(ids[0]).brief.clone(),
                footprint: self.footprint(ids[0]).name.clone(),
                maker: p.source.maker.clone(),
                mpn: p.source.mpn.clone(),
                lcsc: p.source.lcsc.clone(),
                count,
                unit_usd: p.source.unit_price(count.saturating_mul(devices)),
            });
        }
        lines.sort_by_key(|l| natural(&l.refdes[0]));
        lines
    }

    /// Price of the parts of one device, when every price is known.
    pub fn parts_usd(&self, devices: u32) -> Option<f64> {
        self.bom(devices).iter().map(|l| Some(l.unit_usd? * f64::from(l.count))).sum()
    }
}

/// Sorts `R2` before `R10`.
pub fn natural(refdes: &str) -> (String, u64) {
    let digits = refdes.find(|c: char| c.is_ascii_digit()).unwrap_or(refdes.len());
    (refdes[..digits].to_string(), refdes[digits..].parse().unwrap_or(0))
}
