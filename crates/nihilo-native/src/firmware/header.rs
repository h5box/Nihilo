//! `board.h`, and which of its macros follow from the values of parts.

use nihilo_ir::{Define, Design, NetId, PartClass, PartId, macro_name};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub struct Header {
    /// Name with the prefix, value, comment.
    macros: Vec<(String, String, String)>,
    /// Macros that change with the values of these parts.
    values: BTreeMap<String, Vec<PartId>>,
}

impl Header {
    pub fn of(d: &Design) -> Header {
        let value = |m: &Define| match m.name.as_str() {
            "NAME" => quoted(&d.name),
            "VERSION" => quoted(&d.version),
            _ => m.value.clone(),
        };
        let macros = d.defines().iter().map(|m| (format!("BOARD_{}", m.name), value(m), m.about.replace("*/", "* /"))).collect();
        Header { macros, values: values(d) }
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

    /// Whether these files can name a macro that follows from a value at all. Saves
    /// asking clang.
    pub fn can_matter<'a>(&self, texts: impl Iterator<Item = &'a str>) -> bool {
        // Macros may put a name together.
        let hints = ["_OHMS", "_MILLIOHMS", "_PICOFARADS", "_HERTZ", "##"];
        let mut texts = texts.filter(|t| t.contains("BOARD_"));
        !self.values.is_empty() && texts.any(|t| hints.iter().any(|h| t.contains(h)))
    }

    /// The parts behind the macros that are used.
    pub fn parts(&self, used: impl Fn(&str) -> bool) -> Vec<PartId> {
        let parts: BTreeSet<PartId> = self.values.iter().filter(|(name, _)| used(name)).flat_map(|(_, parts)| parts).copied().collect();
        parts.into_iter().collect()
    }
}

fn values(d: &Design) -> BTreeMap<String, Vec<PartId>> {
    let mut found = BTreeMap::new();
    for (id, part) in d.real_parts().filter(|(_, p)| p.value.is_some()) {
        for unit in ["ohms", "milliohms", "picofarads"] {
            found.insert(format!("BOARD_{}", macro_name(&format!("{}_{unit}", part.path))), vec![id]);
        }
    }
    // The speed of a bus is what its pull-ups allow.
    for bus in d.buses.iter().filter(|b| b.hertz.is_some()) {
        let on_bus = |net: &Option<NetId>| bus.nets.iter().any(|(_, n)| Some(*n) == *net);
        let pulls = d.real_parts().filter(|(id, p)| d.def(*id).class == PartClass::Resistor && p.pins.iter().any(on_bus));
        found.insert(format!("BOARD_{}", macro_name(&format!("{}_hertz", bus.name))), pulls.map(|(id, _)| id).collect());
    }
    found
}

/// A string literal of C for any text.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for b in text.bytes() {
        match b {
            b'"' | b'\\' => out.extend(['\\', b as char]),
            // Two of them could begin a trigraph.
            b' '..=b'~' if b != b'?' => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out + "\""
}

#[cfg(test)]
mod tests {
    use super::quoted;

    #[test]
    fn literals() {
        assert_eq!(quoted("sentinel"), "\"sentinel\"");
        assert_eq!(quoted("a\"b\\c\n\u{e9}?"), "\"a\\\"b\\\\c\\012\\303\\251\\077\"");
    }
}
