//! What a finger with 8 kV on it reaches: the pins of chips behind the contacts of a connector.

use crate::facts::Facts;
use nihilo_ir::*;
use std::collections::BTreeMap;

/// A contact discharge at the highest level of IEC 61000-4-2, and the resistance behind which that stands.
const SPARK_VOLTS: f64 = 8e3;
const SPARK_OHMS: f64 = 330.0;
/// The human body model behind the `esd-hbm` rating, and what counts where a package says nothing: both as `redteam` has them.
const BODY_OHMS: f64 = 1500.0;
const ESD_VOLTS: f64 = 2e3;
/// It takes the 1.2 uC of the spark with 12 V.
const TAKES_FARADS: f64 = 100e-9;

pub fn check(f: &Facts, out: &mut Diags) {
    for (id, p) in f.d.real_parts().filter(|(id, _)| f.d.def(*id).class == PartClass::Connector && f.d.def(*id).on_board()) {
        let mut open: Vec<(String, String)> = Vec::new();
        for (pin, net) in p.pins.iter().enumerate().filter(|(pin, _)| !f.d.def(id).pins[*pin].inside) {
            let signal = net.filter(|n| f.d.nets[*n].kind == NetKind::Signal);
            if let Some(struck) = signal.and_then(|net| reaches(f, net)) {
                open.push((f.d.pin_path(PinRef { part: id, pin }), f.d.pin_path(struck)));
            }
        }
        let Some((contact, struck)) = open.first() else { continue };
        let more = match open.len() {
            1 => String::new(),
            2 => " (and at one more contact)".into(),
            n => format!(" (and at {} more contacts)", n - 1),
        };
        let text = format!("a spark at {contact}{more} goes into a chip, here {struck}, and nothing takes it");
        let help = "`nihilo redteam first` strikes every contact with 8 kV: a clamp from the contact to ground, right at the connector, such as \
                    `diode/esd5z5v0`; or a series resistor so large that little gets through";
        let mut d = Diag::note("C078", text).help(help);
        for (contact, _) in &open {
            d = d.about(contact);
        }
        out.push(f.about(d, id));
    }
}

/// The first pin that gets more than it is made for, through resistors and coils. What is made for a spark takes it away from all behind it.
fn reaches(f: &Facts, contact: NetId) -> Option<PinRef> {
    let mut least: BTreeMap<NetId, f64> = BTreeMap::from([(contact, 0.0)]);
    let mut open = vec![(contact, 0.0)];
    while let Some((net, ohms)) = open.pop() {
        if takes(f, net) {
            continue;
        }
        let amps = SPARK_VOLTS / (SPARK_OHMS + ohms);
        let gives_in = |r: PinRef, pin: &PinDef| {
            let def = f.d.def(r.part);
            let limit = def.ratings.esd_hbm_volts.unwrap_or(ESD_VOLTS) / BODY_OHMS;
            // One that may go far below ground has no diode to it.
            let wide = pin.absolute.is_some_and(|a| a.min < -1.0);
            (pin.kind.is_digital() || pin.kind == PinKind::Analog)
                && !wide
                && def.on_board()
                && def.class != PartClass::Connector
                && amps > limit
        };
        if let Some((r, _)) = f.d.pins_on(net).find(|(r, pin)| gives_in(*r, pin)) {
            return Some(r);
        }
        for w in f.ways(net) {
            let sum = match w.element.kind {
                ElementKind::Resistor => ohms + w.element.params["ohms"],
                ElementKind::Inductor => ohms,
                _ => continue,
            };
            if f.d.nets[w.to].kind == NetKind::Signal && least.get(&w.to).is_none_or(|was| sum < *was) {
                least.insert(w.to, sum);
                open.push((w.to, sum));
            }
        }
    }
    None
}

/// Whether something on this net is made to take a spark, or is large enough to swallow it.
fn takes(f: &Facts, net: NetId) -> bool {
    let made_for_it = |id: PartId| {
        let r = &f.d.def(id).ratings;
        r.esd_contact_volts.is_some() || r.esd_bus_volts.is_some() || r.standoff_volts.is_some()
    };
    let swallows = |id: PartId| {
        let p = &f.d.parts[id];
        f.d.def(id).class == PartClass::Capacitor
            && p.value.is_some_and(|c| c.value >= TAKES_FARADS)
            && p.pins.iter().flatten().any(|n| *n != net && f.d.nets[*n].kind != NetKind::Signal)
    };
    // Whether a diode that names no rating for it survives, `redteam` computes.
    let leads_away = f.ways(net).iter().any(|w| w.element.kind == ElementKind::Diode && f.d.nets[w.to].kind != NetKind::Signal);
    leads_away || f.d.pins_on(net).any(|(r, _)| made_for_it(r.part) || swallows(r.part))
}
