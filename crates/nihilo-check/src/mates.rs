//! Whether what is delivered with a board fits the sockets on it.

use crate::facts::Facts;
use nihilo_ir::*;

/// A part with leads goes to the connectors that carry all of its nets. Two makers may call one housing by two numbers,
/// so this is a warning.
pub fn check(f: &Facts, out: &mut Diags) {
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
