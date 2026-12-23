//! What the source calls parts and modules.

use crate::library::Library;
use crate::modules::Placed;
use crate::parts::{Found, Part, own::pin_name};
use nihilo_ir::{Interface, PartClass};
use std::collections::BTreeSet;

/// What the source calls parts and modules.
pub struct Names {
    /// `r1`, or `usb.ldo` for a part of a module.
    pub parts: Vec<String>,
    pub modules: Vec<String>,
}

/// A name for every part: what it does where there is only one of its kind, else
/// its designator.
pub fn names(found: &Found, library: &Library, modules: &[Placed]) -> Names {
    let role = |p: &Part| {
        let t = &library.types[p.ty];
        if t.own.is_some() {
            return None;
        }
        let word = t.def.package.rsplit('/').next().and_then(|s| s.split('-').next()).filter(|w| w.chars().all(|c| c.is_ascii_lowercase()));
        match t.def.class {
            PartClass::Mcu => Some("mcu".to_string()),
            PartClass::Display => Some(word.unwrap_or("display").to_string()),
            PartClass::Sensor => Some("sensor".into()),
            PartClass::Regulator => Some("ldo".into()),
            PartClass::Sounder => Some("buzzer".into()),
            PartClass::Connector if t.def.ports.iter().any(|p| p.interface == Interface::Usb) => Some("usb".into()),
            _ => None,
        }
    };
    // `u1` would be taken for the U1 of a list, even if that has not been found.
    let listed: BTreeSet<String> = found.list.iter().map(|l| pin_name(&l.designator).to_ascii_lowercase()).collect();
    let mut names = Names { parts: vec![String::new(); found.parts.len()], modules: Vec::new() };
    let designators = found.parts.iter().map(|p| pin_name(&p.designator).to_ascii_lowercase());
    let mut taken: BTreeSet<String> = designators.filter(|d| !d.is_empty()).collect();
    // The first word of `UsbPower`.
    for m in modules {
        let name = &library.modules[m.module].info.name;
        let word: String = name.chars().enumerate().take_while(|(i, c)| *i == 0 || !c.is_ascii_uppercase()).map(|(_, c)| c).collect();
        let name = unused(&word.to_ascii_lowercase(), &taken);
        for (p, inner) in &m.parts {
            names.parts[*p] = format!("{name}.{inner}");
        }
        taken.insert(name.clone());
        names.modules.push(name);
    }
    let alone = |p: &usize| names.parts[*p].is_empty();
    let own: Vec<usize> = (0..found.parts.len()).filter(alone).collect();
    let roles: Vec<Option<String>> = own.iter().map(|p| role(&found.parts[*p])).collect();
    let only = |r: &String| roles.iter().flatten().filter(|o| *o == r).count() == 1;
    let mut used: BTreeSet<String> = BTreeSet::new();
    for (p, role) in own.iter().zip(&roles) {
        let part = &found.parts[*p];
        let own = pin_name(&part.designator).to_ascii_lowercase();
        let name = match role {
            Some(r) if only(r) && !taken.contains(r) => r.clone(),
            _ if own.starts_with(|c: char| c.is_ascii_alphabetic()) => own,
            _ => {
                let letter = library.types[part.ty].def.class.prefix().to_ascii_lowercase();
                (1..).map(|k| format!("{letter}{k}")).find(|n| !taken.contains(n) && !listed.contains(n)).unwrap_or(letter)
            }
        };
        // Two parts may have the same designator.
        let name = unused(&name, &used);
        used.insert(name.clone());
        taken.insert(name.clone());
        names.parts[*p] = name;
    }
    names
}

/// The name itself, or with a number that makes it new.
fn unused(name: &str, taken: &BTreeSet<String>) -> String {
    let numbered = (2..).map(|k| format!("{name}_{k}"));
    std::iter::once(name.to_string()).chain(numbered).find(|n| !taken.contains(n)).unwrap_or_default()
}
