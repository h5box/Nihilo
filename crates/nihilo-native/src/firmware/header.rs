//! `board.h`, and which of its macros follow from the values of parts.

use nihilo_ir::{Design, NetId, PartClass, PartId, macro_name};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub struct Header {
    /// Name with the prefix, value, comment.
    macros: Vec<(String, String, String)>,
    /// Macros that change with the values of these parts.
    values: BTreeMap<String, Vec<PartId>>,
}

impl Header {
    pub fn of(d: &Design, chip: PartId) -> Header {
        let macros = d.defines(chip).into_iter().map(|m| (format!("BOARD_{}", m.name), m.value, m.about.replace("*/", "* /"))).collect();
        Header { macros, values: values(d, chip) }
    }

    /// With `marked`, clang reports each use of a macro that follows from values.
    pub fn text(&self, marked: bool) -> String {
        let mut out = "/* board.h - what the hardware source says about this device, for the firmware.\n \
                        * The handles need hal.h. */\n#ifndef BOARD_H\n#define BOARD_H\n\n"
            .to_string();
        for (name, value, about) in &self.macros {
            let _ = writeln!(out, "#define {name} {value} /* {about} */");
            if marked && self.values.contains_key(name) {
                let _ = writeln!(out, "#pragma clang deprecated({name}, \"\")");
            }
        }
        out + "\n#endif\n"
    }

    /// All macros, except those every device has.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.macros.iter().map(|m| m.0.as_str()).filter(|n| !matches!(*n, "BOARD_NAME" | "BOARD_VERSION"))
    }

    /// Whether texts that contain these words can name a macro that follows from a
    /// value at all. Saves asking clang.
    pub fn can_matter(&self, contain: impl Fn(&str) -> bool) -> bool {
        // Macros may put a name together, from pieces in several files.
        let ends = self.values.keys().filter_map(|name| Some(&name[name.rfind('_')?..]));
        !self.values.is_empty() && contain("BOARD_") && ends.chain(["##"]).any(contain)
    }

    /// The parts behind the macros that are used.
    pub fn parts(&self, used: impl Fn(&str) -> bool) -> Vec<PartId> {
        let parts: BTreeSet<PartId> = self.values.iter().filter(|(name, _)| used(name)).flat_map(|(_, parts)| parts).copied().collect();
        parts.into_iter().collect()
    }
}

fn values(d: &Design, chip: PartId) -> BTreeMap<String, Vec<PartId>> {
    let mut found = BTreeMap::new();
    for (id, _) in d.real_parts() {
        found.extend(d.value_macros(chip, id).into_iter().map(|name| (format!("BOARD_{name}"), vec![id])));
    }
    // The speed of a bus is what its pull-ups allow.
    for bus in d.buses.iter().filter(|b| b.chip == chip && b.hertz.is_some()) {
        let on_bus = |net: &Option<NetId>| bus.nets.iter().any(|(_, n)| Some(*n) == *net);
        let pulls = d.real_parts().filter(|(id, p)| d.def(*id).class == PartClass::Resistor && p.pins.iter().any(on_bus));
        found.insert(format!("BOARD_{}", macro_name(&format!("{}_hertz", bus.name))), pulls.map(|(id, _)| id).collect());
    }
    found
}
