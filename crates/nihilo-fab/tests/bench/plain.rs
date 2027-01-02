//! Designs of nothing but pads and nets: enough for placer, router and judges, and all that
//! a board of others tells.

use crate::devices;
use nihilo_ir::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct PlainPart {
    /// `R12`
    pub refdes: String,
    pub footprint: Footprint,
    pub class: PartClass,
    /// Net of every pad number.
    pub nets: BTreeMap<String, String>,
    pub hints: Vec<PlacementHint>,
}

/// What the first letters of a designator say.
pub fn class_of(refdes: &str) -> PartClass {
    let letters: String = refdes.chars().take_while(char::is_ascii_alphabetic).collect();
    match &letters.to_uppercase()[..] {
        "R" | "RN" | "VR" | "RV" => PartClass::Resistor,
        "C" => PartClass::Capacitor,
        "L" | "FB" => PartClass::Inductor,
        "F" => PartClass::Fuse,
        "D" | "LED" => PartClass::Diode,
        "Q" | "T" => PartClass::Transistor,
        "U" | "IC" | "Y" | "X" => PartClass::Logic,
        "J" | "P" | "CN" | "CON" | "K" | "USB" | "BT" | "JP" => PartClass::Connector,
        "SW" | "S" | "BTN" => PartClass::Switch,
        _ => PartClass::Other,
    }
}

/// What a net is, by its name.
fn kind_of(name: &str) -> NetKind {
    let name = name.rsplit('/').next().unwrap_or(name).to_uppercase();
    let is = |starts: &[&str]| starts.iter().any(|s| name.starts_with(s));
    match () {
        () if is(&["GND", "VSS", "DGND", "AGND"]) => NetKind::Ground,
        () if is(&["+", "-", "VCC", "VDD", "VBUS", "VBAT", "VIN", "3V3", "3.3V", "5V", "12V", "24V"]) => NetKind::Power,
        () => NetKind::Signal,
    }
}

fn pin(num: &str) -> PinDef {
    PinDef {
        name: num.into(),
        pads: vec![num.into()],
        kind: PinKind::Passive,
        supply: None,
        against: None,
        operating: None,
        per: None,
        absolute: None,
        absolute_over_supply: None,
        vih: None,
        vil: None,
        drive_ohms: None,
        pull_ohms: None,
        max_amps: None,
        leakage_amps: None,
        clamp_max_amps: None,
        draws_amps: None,
        farads: None,
        resolution: None,
        rests_high: None,
        off_while: None,
        required: false,
        optional: false,
        inside: false,
        thermistor: None,
    }
}

/// Puts a design together. `None` if there is no ground on it.
pub fn design(name: &str, board: BoardSpec, parts: Vec<PlainPart>) -> Option<Design> {
    // Whatever else a design has comes from the smallest that the language can say.
    let mut d = devices::blank();
    d.name = name.into();
    d.board = board;
    (d.defs, d.parts, d.nets) = (Vec::new(), Vec::new(), Vec::new());
    (d.functions, d.buses, d.scenarios, d.enclosure) = (Vec::new(), Vec::new(), Vec::new(), None);
    d.stated.clear();
    let mut nets: BTreeMap<&str, Vec<PinRef>> = BTreeMap::new();
    for (part, p) in parts.iter().enumerate() {
        for (pin, net) in p.nets.values().enumerate() {
            nets.entry(net).or_default().push(PinRef { part, pin });
        }
    }
    // A pin alone on its net is not connected.
    nets.retain(|name, pins| !name.is_empty() && pins.len() > 1);
    let index: BTreeMap<&str, NetId> = nets.keys().enumerate().map(|(i, name)| (*name, i)).collect();
    for (net, pins) in &nets {
        d.nets.push(Net {
            name: (*net).into(),
            kind: kind_of(net),
            volts: None,
            class: NetClass::default(),
            pins: pins.clone(),
            origin: None,
            over: None,
            apart: false,
        });
    }
    let grounds = (0..d.nets.len()).filter(|n| d.nets[*n].kind == NetKind::Ground);
    d.ground = grounds.max_by_key(|n| d.nets[*n].pins.len())?;
    for (i, p) in parts.iter().enumerate() {
        d.defs.push(PartDef {
            name: p.footprint.name.clone(),
            package: "bench".into(),
            version: "1.0.0".into(),
            brief: String::new(),
            class: p.class,
            pins: p.nets.keys().map(|num| pin(num)).collect(),
            ports: Vec::new(),
            functions: Vec::new(),
            footprints: vec![p.footprint.clone()],
            body: Body::default(),
            ratings: Ratings::default(),
            needs: Vec::new(),
            stimuli: Vec::new(),
            params: Vec::new(),
            behavior: None,
            through: None,
            off_board: false,
            plug: None,
            plug_pins: Vec::new(),
            plug_varies: None,
            analog: Vec::new(),
            mass_g: None,
            forgets: None,
            assumes: Vec::new(),
            drivers: Vec::new(),
            accessories: Vec::new(),
            mates: Vec::new(),
            fails: Vec::new(),
            tells_temperature: false,
            lens: None,
            screen: None,
            span: None,
        });
        d.parts.push(Part {
            path: p.refdes.to_lowercase(),
            refdes: p.refdes.clone(),
            def: i,
            value: None,
            pins: p.nets.values().map(|n| index.get(&n[..]).copied()).collect(),
            source: Sourcing::default(),
            footprint: 0,
            elements: Vec::new(),
            params: BTreeMap::new(),
            options: BTreeMap::new(),
            hints: p.hints.clone(),
            origin: None,
            inferred: None,
        });
    }
    Some(d)
}
