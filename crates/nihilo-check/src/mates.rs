//! Whether what is delivered with a board fits the sockets on it.

use crate::facts::Facts;
use nihilo_ir::*;
use std::collections::BTreeSet;

/// A cable of the bench or of a robot has less, ohms.
const CABLE_OHMS: f64 = 1.0;

/// A part with leads goes to the connectors that carry all of its nets. Two makers may call one housing by two numbers,
/// so this is a warning.
pub fn check(f: &Facts, out: &mut Diags) {
    contacts(f, out);
    for (id, p) in f.d.parts.iter().enumerate() {
        let def = f.d.def(id);
        let Some(plug) = def.plug.as_ref().filter(|_| def.class != PartClass::Connector) else { continue };
        let ends: Vec<NetId> = p.pins.iter().flatten().copied().filter(|n| reaches_board(f, id, *n)).collect();
        if ends.iter().all(|n| f.d.nets[*n].kind == NetKind::Ground) {
            continue;
        }
        let carries = |part: PartId| ends.iter().all(|n| f.d.parts[part].pins.contains(&Some(*n)));
        let sockets = f.d.real_parts().filter(|(s, _)| f.d.def(*s).class == PartClass::Connector && carries(*s));
        let takes: Vec<(PartId, &String)> = sockets.filter_map(|(s, _)| Some((s, f.d.def(s).plug.as_ref()?))).collect();
        if takes.is_empty() || takes.iter().any(|(_, x)| *x == plug) {
            continue;
        }
        let names: Vec<String> = takes.iter().map(|(s, x)| format!("{} takes {x}", f.path(*s))).collect();
        let text = format!("{} has the plug {plug}, and {}", p.path, names.join(", "));
        let mut d =
            Diag::warning("C068", text).help("take the socket that belongs to this plug, or change the plug and say so in the package");
        for (s, _) in &takes {
            d = d.about(f.path(*s));
        }
        out.push(f.about(d, id));
    }
}

/// Whether anything on the board hangs on this net: the shaft of a servo ends in the world.
fn reaches_board(f: &Facts, part: PartId, net: NetId) -> bool {
    f.d.pins_on(net).any(|(r, _)| r.part != part && f.d.def(r.part).on_board())
}

/// The same nets at other contacts of the same housing. Of a socket with several parts on it the first one tells.
fn contacts(f: &Facts, out: &mut Diags) {
    let mut told: BTreeSet<(PartId, Vec<usize>)> = BTreeSet::new();
    for (id, p) in f.d.parts.iter().enumerate() {
        let def = f.d.def(id);
        let Some(plug) = def.plug.as_ref().filter(|_| !def.plug_pins.is_empty() && def.class != PartClass::Connector) else { continue };
        // What lies at each contact of the plug, and all nets that a cable joins with it.
        let wanted: Vec<Option<(usize, NetId, BTreeSet<NetId>)>> =
            def.plug_pins.iter().map(|pin| pin.and_then(|i| p.pins[i].map(|net| (i, net, behind_cables(f, net))))).collect();
        for (s, _) in f.d.real_parts() {
            let socket = f.d.def(s);
            if socket.class != PartClass::Connector || socket.plug.as_ref() != Some(plug) {
                continue;
            }
            let has: Vec<Option<NetId>> = (1..=wanted.len()).map(|n| contact(f, s, n)).collect();
            if !wanted.iter().flatten().all(|(_, _, nets)| has.iter().flatten().any(|net| nets.contains(net))) {
                continue;
            }
            if let Some(why) = &def.plug_varies {
                if told.insert((s, Vec::new())) {
                    let text = format!("nobody can say how the plug {plug} of {} is wired: {why}", p.path);
                    let d = Diag::note("C082", text)
                        .about(f.path(s))
                        .help("measure at the plug before you connect it, and turn its contacts round if they differ");
                    out.push(f.about(d, id));
                }
                continue;
            }
            let differs: Vec<(usize, &str, &str, NetId)> = wanted
                .iter()
                .zip(&has)
                .enumerate()
                .filter_map(|(n, (want, has))| {
                    let (pin, net, nets) = want.as_ref()?;
                    let is = has.filter(|net| !nets.contains(net)).map(|net| f.d.nets[net].name.as_str());
                    let open = has.is_none().then_some("open");
                    Some((n + 1, is.or(open)?, def.pins[*pin].name.as_str(), *net))
                })
                .collect();
            if differs.is_empty() || !told.insert((s, differs.iter().map(|d| d.0).collect())) {
                continue;
            }
            let each: Vec<String> = differs
                .iter()
                .enumerate()
                .map(|(i, (n, is, pin, net))| {
                    let (first, second) = if i == 0 { ("", " of the socket is") } else { ("; ", "") };
                    format!("{first}contact {n}{second} {is}, of the plug {pin} ({})", f.d.nets[*net].name)
                })
                .collect();
            let text = format!("{} and the plug {plug} of {} differ: {}", f.path(s), p.path, each.concat());
            let d = Diag::error("C082", text)
                .about(f.path(s))
                .help("wire the socket in the order of the plug; `nihilo explain` of both packages names their contacts");
            out.push(f.about(d, id));
        }
    }
}

/// The net at the pad with this number.
fn contact(f: &Facts, socket: PartId, number: usize) -> Option<NetId> {
    let number = number.to_string();
    let pin = f.d.def(socket).pins.iter().position(|p| p.pads.contains(&number))?;
    f.d.parts[socket].pins[pin]
}

/// This net and those at the other ends of the cables that hang on it.
fn behind_cables(f: &Facts, net: NetId) -> BTreeSet<NetId> {
    let (mut seen, mut next) = (BTreeSet::from([net]), vec![net]);
    while let Some(net) = next.pop() {
        for w in f.ways(net) {
            let ohms = match w.element.kind {
                ElementKind::Resistor => w.element.params["ohms"],
                ElementKind::Switch if w.element.params.get("closed").is_some_and(|v| *v > 0.5) => w.element.params["ron"],
                _ => continue,
            };
            if ohms <= CABLE_OHMS && !f.d.def(w.part).on_board() && seen.insert(w.to) {
                next.push(w.to);
            }
        }
    }
    seen
}
