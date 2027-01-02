//! What a layout follows from. Whoever lays out no more than this knows by what to name the result: nothing else can have had a part in it.
//! Each structure is taken apart field by field, so one more field does not compile before somebody has decided.

use super::back::Flows;
use super::demands::Shown;
use super::place::rings::MOST_OHMS;
use crate::drc::OPENS;
use nihilo_ir::*;
use std::collections::BTreeMap;

/// The device as [`super::layout_for`] sees it with these currents, and whether anything of it is asked how warm it gets. The value of a
/// resistor, a price, a model, a scenario or a sentence is not in it, so changing one keeps the board. The layout of this is that of `d`, to
/// the last bit; only what is said of a board that cannot be made needs all of `d`. The case is still whole in it: without warm copper
/// only its walls and plungers are read.
pub fn reads(d: &Design, shown: &Shown) -> (Design, bool) {
    let warm = shown.laid_for(d).nets.iter().any(|n| n.class.amps.is_some()) || Flows::of(d, shown).ground.is_some();
    let Design {
        name: _,
        version: _,
        brief: _,
        says: _,
        used: _,
        defs,
        parts,
        nets,
        plugs,
        leads,
        pairs,
        taps,
        ground,
        functions,
        buses: _,
        board,
        stated: _,
        enclosure,
        limits,
        firmware: _,
        libraries: _,
        scenarios: _,
        torn: _,
        search: _,
        safety: _,
        notes: _,
    } = d;
    // Copper that much flows in is as warm as the room and its own heat make it.
    let limits = if warm { Limits { ambient_c: limits.ambient_c, ..Limits::default() } } else { Limits::default() };
    let seen = Design {
        limits,
        defs: defs.iter().map(def).collect(),
        parts: parts.iter().map(|p| part(p, defs[p.def].on_board())).collect(),
        nets: nets.iter().map(|n| Net { origin: None, ..n.clone() }).collect(),
        plugs: plugs.clone(),
        leads: leads.clone(),
        pairs: pairs.clone(),
        taps: taps.clone(),
        ground: *ground,
        functions: functions.clone(),
        board: board.clone(),
        enclosure: enclosure.clone(),
        ..Design::default()
    };
    (seen, warm)
}

fn def(def: &PartDef) -> PartDef {
    let PartDef {
        name: _,
        package: _,
        version: _,
        brief: _,
        class,
        pins,
        ports,
        functions: _,
        footprints,
        body,
        ratings,
        needs: _,
        stimuli,
        params: _,
        behavior,
        through,
        drivers: _,
        accessories,
        mates: _,
        off_board,
        plug: _,
        plug_pins: _,
        plug_varies: _,
        analog: _,
        mass_g: _,
        forgets: _,
        assumes: _,
        fails: _,
        tells_temperature: _,
        lens: _,
        screen: _,
        span: _,
    } = def;
    // Only that there is a model.
    let model = |_: &Behavior| Behavior {
        kind: BehaviorKind::Device,
        file: String::new(),
        symbol: String::new(),
        shows_text: false,
        takes_text: false,
        lines: false,
        supply: None,
        supply_on: 0.0,
        supply_off: 0.0,
        tunes: Default::default(),
    };
    // Only what they are called: a part with a temperature stands away from warm ones.
    let called = |s: &StimulusDef| StimulusDef {
        name: s.name.clone(),
        default: Quantity { value: 0.0, unit: Unit::One },
        range: None,
        bench: None,
        passing: false,
        differs: false,
        instrument: false,
        aside: false,
        brief: String::new(),
        ask: None,
        hand: None,
    };
    PartDef {
        name: String::new(),
        package: String::new(),
        version: String::new(),
        brief: String::new(),
        class: *class,
        pins: pins.clone(),
        ports: ports.clone(),
        functions: Vec::new(),
        footprints: footprints.clone(),
        body: body.clone(),
        ratings: ratings.clone(),
        needs: Vec::new(),
        stimuli: stimuli.iter().map(called).collect(),
        params: Vec::new(),
        behavior: behavior.as_ref().map(model),
        through: *through,
        drivers: Vec::new(),
        // Only whether there are any.
        accessories: accessories
            .iter()
            .take(1)
            .map(|_| Accessory { count: 1, brief: String::new(), source: Sourcing::default() })
            .collect(),
        mates: Vec::new(),
        off_board: *off_board,
        plug: None,
        plug_pins: Vec::new(),
        plug_varies: None,
        analog: Vec::new(),
        mass_g: None,
        forgets: None,
        assumes: Vec::new(),
        fails: Vec::new(),
        tells_temperature: false,
        lens: None,
        screen: None,
        span: None,
    }
}

fn part(p: &Part, on_board: bool) -> Part {
    let Part { path, refdes, def, value: _, pins, source, footprint, elements, params, options, hints, origin: _, inferred: _ } = p;
    let amps = params.get("amps").map(|q| ("amps".to_string(), *q));
    Part {
        path: path.clone(),
        refdes: refdes.clone(),
        def: *def,
        value: None,
        pins: pins.clone(),
        // Whether it is bought at all, and who puts it on.
        source: Sourcing {
            mpn: if source.mpn.is_empty() { String::new() } else { "some".into() },
            lcsc: source.lcsc.as_ref().map(|_| String::new()),
            price_usd: source.price_usd.iter().take(1).map(|_| (1, 0.0)).collect(),
            by_hand: source.by_hand,
            ..Sourcing::default()
        },
        footprint: *footprint,
        elements: elements.iter().map(|e| element(e, on_board)).collect(),
        params: amps.into_iter().collect(),
        options: options.iter().filter(|(word, _)| OPENS.contains(&word.as_str())).map(|(a, b)| (a.clone(), b.clone())).collect(),
        hints: hints.clone(),
        origin: None,
        inferred: None,
    }
}

/// What an element joins and of what kind it is. Of its numbers counts whether a resistor is a shunt and whether a capacitor is a brittle
/// one, and beside the board what a resistor lets through.
fn element(e: &Element, on_board: bool) -> Element {
    let params = e.params.iter().filter_map(|(name, value)| {
        let value = match (e.kind, name.as_str()) {
            (ElementKind::Resistor, "ohms") if !on_board => *value,
            (ElementKind::Resistor, "ohms") if *value <= MOST_OHMS => 0.0,
            (ElementKind::Resistor, "ohms") => 1.0,
            (ElementKind::Capacitor, "farads") => 1.0,
            (ElementKind::Capacitor, "v_half") if *value > 0.0 => 1.0,
            (ElementKind::Capacitor, "v_half") => 0.0,
            _ => return None,
        };
        Some((name.clone(), value))
    });
    Element { name: String::new(), kind: e.kind, nodes: e.nodes.clone(), params: params.collect(), bind: BTreeMap::new() }
}
